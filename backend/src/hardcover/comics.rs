//! Comics and graphic novels among Hardcover's books: which of its search
//! hits are comics, which are manga, and what a comics search lists.
//!
//! Hardcover has no one mark for a comic. Asked on 2026-12-20 about
//! Invincible, Batman, Saga, The Walking Dead, Spider-Man and X-Men:
//!
//! - Its category "Graphic Novel" (`book_category_id` 4) is right when it
//!   is set and often is not: *Batman, Vol. 1: I Am Gotham*, half of The
//!   Walking Dead's volumes and most X-Men collections are plain "Book" (1).
//! - Its genres "Comics", "Graphic Novels" and "Comics & Graphic Novels"
//!   cover most of those, and miss others the category has (*Batman: The
//!   Killing Joke* is filed under "Superheroes" alone, *Saga* volumes 1 to
//!   5 under "Science Fiction").
//!
//! So the search asks for either (`FILTER`), and `kind` reads each hit
//! again, because the genre is also given to prose: Stanisław Lem's novel
//! *The Invincible* is filed under "Comics" and was the first answer for
//! "invincible". Manga is under the same marks (every volume of Berserk)
//! and belongs to AniList's Manga, so it is told apart and left out.
//!
//! Collected editions stay: a comic is read in trade paperbacks,
//! compendiums and omnibuses, which is what Hardcover's "compilation" says
//! of nearly every one of them. That is why none of the book rules about
//! sets (`literature`) are used here.
//!
//! Known limits: a film's novelisation filed under "Comics" with no
//! audiobook reads exactly like a comic (the 1989 *Batman* one stays), and
//! a manga Hardcover files under "Comics" alone, with nothing in its name
//! or genres saying manga, stays unless AniList lists it by that name
//! (`without_manga`).

use serde_json::{json, Value};

use crate::text::{self, Closeness};
use crate::tmdb::models::SearchItem;

/// What Hardcover's search is narrowed to (a Typesense filter): its
/// graphic-novel category, or one of its three comics genres.
pub const FILTER: &str =
    "book_category_id:=4 || genres:=[`Comics`,`Graphic Novels`,`Comics & Graphic Novels`]";

/// Hardcover's category for a graphic novel, and for a light novel.
const GRAPHIC_NOVEL: i64 = 4;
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
    /// A book of words, or nothing that says comic at all.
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
/// under "Anime & Manga", and *Saga, Vol. 6* carries it among ten genres.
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

/// What a hit is. Pure.
///
/// Manga first, since it carries the comics marks too. Then the category
/// decides when it says graphic novel. A comics genre alone decides unless
/// the book has an audiobook and nobody drew it: that is a novel filed
/// under "Comics" (Lem's *The Invincible*, the prose *Batman: No Man's
/// Land*). A comic with an audiobook and the category (*The Walking Dead,
/// Vol. 2*) is still a comic.
pub fn kind(hit: &Hit<'_>) -> Kind {
    if hit.category == Some(LIGHT_NOVEL)
        || hit.genres.iter().any(|g| filed_as_manga(g))
        || hit.names.iter().any(|n| named_as_manga(n))
    {
        return Kind::Manga;
    }
    if hit.category == Some(GRAPHIC_NOVEL) {
        return Kind::Comic;
    }
    let filed = hit.genres.iter().any(|g| {
        let g = g.to_lowercase();
        g.contains("comic") || g.contains("graphic novel")
    });
    if !filed {
        return Kind::Prose;
    }
    let drawn = hit.roles.iter().any(|r| {
        let r = r.to_lowercase();
        DRAWN.iter().any(|d| r.contains(d))
    });
    if hit.audiobook && !drawn {
        Kind::Prose
    } else {
        Kind::Comic
    }
}

/// Names of several books in one box, which is a product and not a comic
/// to read. A compendium or an omnibus is one book and is not here.
const BOXES: [&str; 5] = [
    "box set",
    "boxed set",
    "boxset",
    "slipcase",
    "collection set",
];

/// Why a hit is not listed among comics, if it is not: what `kind` says,
/// a box set, an audio drama, or what the book rules call no book at all
/// (a coloring book, a study guide). The book rules about sets and about
/// unread records are not asked: a collected edition is how a comic is
/// read, and whether a record nobody shelved is listed is the quality
/// gate's to say, as for any book.
fn left_out(doc: &Value) -> Option<&'static str> {
    match kind(&hit(doc)) {
        Kind::Manga => return Some("manga"),
        Kind::Prose => return Some("not-a-comic"),
        Kind::Comic => {}
    }
    let name = doc["title"].as_str().unwrap_or_default();
    if super::audio_drama(name) {
        return Some("not-a-book");
    }
    let spaced = format!(" {} ", text::words(name).join(" "));
    if BOXES.iter().any(|b| spaced.contains(&format!(" {b} "))) {
        return Some("set");
    }
    let genres: Vec<String> = strings(&doc["genres"]).map(str::to_string).collect();
    use crate::literature::Why;
    match crate::literature::judge(&super::as_book(doc, &genres)) {
        Some(Why::Set | Why::Unread | Why::Manga) | None => None,
        Some(why) => Some(why.as_str()),
    }
}

/// A series' name without what stands in brackets after it: "Invincible
/// (Collected Editions)" is Invincible, "Astonishing X-Men (2004)
/// (Collected Editions)" is Astonishing X-Men. Brackets say which printing
/// or run, and a series is typed by its name.
pub fn bare(name: &str) -> &str {
    let mut name = name.trim();
    while name.ends_with(')') {
        match name.rfind('(') {
            Some(at) if at > 0 => name = name[..at].trim_end(),
            _ => break,
        }
    }
    name
}

/// A comic from Hardcover's search as a list item in TMDB's shape: a book
/// like any other of Hardcover's (`hardcover::as_item`), with the comics
/// verdict in place of the book one and its series under its bare name, so
/// `ranking::series_in_order` reads "Invincible" and not "Invincible
/// (Collected Editions)", which no one types.
pub fn as_item(doc: &Value) -> Option<Value> {
    let mut item = super::as_item(doc)?;
    item["left_out"] = json!(left_out(doc));
    let series: Vec<Value> = doc["featured_series"]["series"]["name"]
        .as_str()
        .map(|name| json!({ "name": bare(name), "place": doc["featured_series"]["position"].as_f64() }))
        .into_iter()
        .collect();
    item["series"] = json!(series);
    Some(item)
}

/// Hardcover's documents as the cards a comics search lists, each once.
pub fn listed(docs: &[Value]) -> Vec<SearchItem> {
    let mut out: Vec<SearchItem> = Vec::new();
    for doc in docs {
        let Some(item) = as_item(doc).and_then(|v| SearchItem::from_value(&v, Some("book"))) else {
            continue;
        };
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// How a name is asked of Hardcover: as typed, and for two or three words
/// with each pair of neighbours run together as well. Its search keeps
/// "Spider-Man" and "X-Men" as one word each: "spider man" found 27 comics
/// (the first of them a prose novel) and "x men" 3, where "spiderman" and
/// "xmen" find what the hyphenated names do, 1,368 and 1,335. A pair that
/// starts with an article is not tried: "thewalking dead" is no name.
pub fn spellings(term: &str) -> Vec<String> {
    let term = term.split_whitespace().collect::<Vec<_>>().join(" ");
    let term = term.to_lowercase();
    let words: Vec<&str> = term.split(' ').collect();
    let mut out = vec![term.clone()];
    if !(2..=3).contains(&words.len()) {
        return out;
    }
    for at in 0..words.len() - 1 {
        if matches!(words[at], "the" | "a" | "an") {
            continue;
        }
        let mut joined: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        let next = joined.remove(at + 1);
        joined[at].push_str(&next);
        let spelling = joined.join(" ");
        if !out.contains(&spelling) {
            out.push(spelling);
        }
    }
    out
}

/// The most places a series may have and still be listed whole. "Batman
/// (1940-2011)" has 686 and "Batman Post-Crisis" 201: those are a
/// publisher's whole line, not something read in order.
const PLACES_MOST: i64 = 60;

/// The series a comics search's words name, by its Hardcover id: the
/// series of the best read comic whose series, bare of its brackets, is
/// exactly what was typed ("invincible" is "Invincible (Collected
/// Editions)", 25 places). Its single issues are a series of their own
/// (144 places for Invincible) and are never the one meant; a hit with no
/// place in the series does not speak for it.
pub fn series_asked(docs: &[Value], term: &str) -> Option<i64> {
    docs.iter()
        .filter(|doc| kind(&hit(doc)) == Kind::Comic)
        .filter_map(|doc| {
            let featured = &doc["featured_series"];
            let series = &featured["series"];
            let name = series["name"].as_str()?;
            if name.to_lowercase().contains("single issues") {
                return None;
            }
            featured["position"].as_f64()?;
            let places = series["primary_books_count"].as_i64().unwrap_or(0);
            (crate::ranking::names(bare(name), term) == Closeness::Exact
                && (2..=PLACES_MOST).contains(&places))
            .then(|| {
                (
                    super::number(&series["id"]),
                    doc["users_count"].as_i64().unwrap_or(0),
                )
            })
        })
        .max_by_key(|(_, readers)| *readers)
        .and_then(|(id, _)| id)
}

/// A series' collected editions as search cards, one for each place
/// (`hardcover::one_per_place`), each carrying the series' bare name and
/// its place so they list in order. `series` is one series of
/// `hardcover::series_sets`' answer.
pub fn series_listed(series: &Value) -> Vec<SearchItem> {
    let Some(series_name) = series["name"].as_str().map(bare) else {
        return Vec::new();
    };
    super::one_per_place(&series["books"])
        .into_iter()
        .filter_map(|(place, entry)| {
            let book = &entry["book"];
            let people = || book["cached_contributors"].as_array().into_iter().flatten();
            // Who wrote it first; a comic often names nobody as "Author".
            let writes = |c: &&Value| {
                c["contribution"].is_null()
                    || matches!(c["contribution"].as_str(), Some("Author" | "Writer"))
            };
            let mut authors: Vec<&str> = people()
                .filter(writes)
                .filter_map(|c| c["author"]["name"].as_str())
                .collect();
            if authors.is_empty() {
                authors = people()
                    .filter_map(|c| c["author"]["name"].as_str())
                    .collect();
            }
            authors.truncate(3);
            let card = json!({
                "id": super::number(&book["id"])?,
                "media_type": "book",
                "source": "hardcover",
                "name": crate::openlibrary::tidy(book["title"].as_str()?),
                "release_date": super::number(&book["release_year"]).map(|y| y.to_string()),
                "poster_path": super::cover_path(book["cached_image"]["url"].as_str()),
                "vote_average": super::score(&book["rating"], &book["ratings_count"]),
                "vote_count": book["ratings_count"].as_i64(),
                "popularity": book["users_count"].as_f64(),
                "authors": authors,
                "series": [{ "name": series_name, "place": place }],
            });
            SearchItem::from_value(&card, Some("book"))
        })
        .collect()
}

/// The collected editions of the series named, in the series' order: they
/// keep the ranks their scores gave them and take them first book first,
/// as `ranking::series_in_order` does for a book series. That one leaves a
/// book alone when its own name answers better than its series, which is
/// right for *The Hunger Games* and wrong here: half of a comic's books
/// are named for the series and a colon ("Invincible: Compendium, Vol.
/// 2"), which scores as the name itself, so the second compendium stood
/// first for "invincible" and volume 17 after the compendium of place 18.
/// So every book filed under the series named is placed, such a name
/// first counted as one that starts with the words; only a book whose
/// whole name is what was typed keeps its own rank. Two books of one
/// place stand the better read first, and no two share a rank, or the
/// list's order among equals would decide. Call after `ranking::mark`.
pub fn series_in_order(items: &mut [SearchItem], term: &str) {
    let whole = |name: &str| crate::ranking::names(name, term) == Closeness::Exact;
    // What the score reads as the name itself: the part before a colon.
    let before_colon = |name: &str| whole(name.split(':').next().unwrap_or(name));
    let place = |item: &SearchItem| {
        item.series
            .iter()
            .find(|s| whole(&s.name))
            .map(|s| s.place.unwrap_or(f64::MAX))
    };
    let mut members: Vec<(usize, f64)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| !whole(&item.name))
        .filter_map(|(at, item)| Some((at, place(item)?)))
        .collect();
    if members.len() < 2 {
        return;
    }
    let colon =
        crate::ranking::points(Closeness::Exact) - crate::ranking::points(Closeness::Starts);
    for (at, _) in &members {
        let item = &mut items[*at];
        if let (true, Some(rank)) = (before_colon(&item.name), item.rank.as_mut()) {
            *rank -= colon;
        }
    }
    let mut ranks: Vec<f64> = members
        .iter()
        .map(|(at, _)| items[*at].rank.unwrap_or(0.0))
        .collect();
    ranks.sort_by(|a, b| b.total_cmp(a));
    let readers = |at: usize| items[at].popularity.unwrap_or(0.0);
    members.sort_by(|a, b| {
        a.1.total_cmp(&b.1)
            .then(readers(b.0).total_cmp(&readers(a.0)))
    });
    let mut last = f64::MAX;
    for ((at, _), rank) in members.into_iter().zip(ranks) {
        last = rank.min(last - 0.1);
        items[at].rank = Some((last * 10.0).round() / 10.0);
    }
}

/// Words a name is not found by: typed or not, they decide nothing.
const SMALL_WORDS: [&str; 6] = ["a", "an", "and", "of", "the", "to"];

/// Whether a comic answers what was typed: its name or its series' holds
/// every word, or the words run together ("spiderman" is in *Spider-Man:
/// Blue*, "x men" in *Astonishing X-Men*), or its name and writers hold
/// them between them ("kirkman invincible").
fn answers(item: &SearchItem, typed: &[String]) -> bool {
    let named = |name: &str| {
        if text::closeness(name, typed) <= Closeness::AllWords {
            return true;
        }
        let have = text::words(name);
        let run = typed.concat();
        (0..have.len()).any(|from| have[from..].concat().starts_with(&run))
    };
    if named(&item.name) || item.series.iter().any(|s| named(&s.name)) {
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

/// Readers from which a comic that shares a manga's name is taken as a
/// comic of its own, as a book is (`quality::READ_AS_A_BOOK`).
const READ_AS_A_COMIC: f64 = 100.0;

/// The names a comic may share with a manga: its own, the series its name
/// says it is a volume of ("Neon Genesis Evangelion: The Shinji Ikari
/// Raising Project, Vol. 3"), and the series Hardcover files it under.
fn bases(item: &SearchItem) -> Vec<String> {
    let plain = |name: &str| text::words(name).join(" ");
    let mut out = vec![plain(&item.name)];
    out.extend(crate::quality::series_of_volume(&item.name).map(|s| plain(&s)));
    out.extend(item.series.iter().map(|s| plain(&s.name)));
    out
}

/// Comics that are a listed manga's volumes go to Manga: Hardcover files
/// the less read ones under "Comics" alone, with nothing that says manga.
/// `manga` is what the Manga list shows for the same words. A name that is
/// read as a comic here (a hundred readers on any book of it) is never
/// given away: *Saga* must not leave for a manga that happens to be called
/// Saga. A comic on the bookshelf stays.
pub fn without_manga(items: &mut Vec<SearchItem>, manga: &[SearchItem]) {
    if manga.is_empty() {
        return;
    }
    let manga_names: Vec<String> = manga
        .iter()
        .map(|m| text::words(&m.name).join(" "))
        .collect();
    let based: Vec<Vec<String>> = items.iter().map(bases).collect();
    // Names that are comics in their own right.
    let read: Vec<&String> = items
        .iter()
        .zip(&based)
        .filter(|(i, _)| i.popularity.unwrap_or(0.0) >= READ_AS_A_COMIC)
        .flat_map(|(_, b)| b)
        .collect();
    let gone: Vec<bool> = based
        .iter()
        .map(|b| {
            b.iter()
                .any(|name| manga_names.contains(name) && !read.contains(&name))
        })
        .collect();
    let mut at = 0;
    items.retain(|item| {
        at += 1;
        item.in_library.is_some() || !gone[at - 1]
    });
}

/// The rules over a comics list: what `left_out` named goes, then what
/// does not answer the words (Hardcover answers "project hail mary" with
/// every comic that has "project" in its name), then a listed manga's
/// volumes, then second records of one comic (`literature::one_per_work`).
/// A comic on the bookshelf always stays. Call after the library is marked.
pub fn screen(items: &mut Vec<SearchItem>, term: &str, manga: &[SearchItem]) {
    let typed = text::words(term);
    items.retain(|i| i.in_library.is_some() || (i.left_out.is_none() && answers(i, &typed)));
    without_manga(items, manga);
    crate::literature::one_per_work(items);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_asked_as_typed_and_run_together() {
        assert_eq!(spellings("Invincible"), ["invincible"]);
        assert_eq!(spellings("Spider-Man"), ["spider-man"]);
        assert_eq!(spellings("spider  man"), ["spider man", "spiderman"]);
        assert_eq!(
            spellings("ultimate x men"),
            ["ultimate x men", "ultimatex men", "ultimate xmen"]
        );
        // An article starts no name, and a long name is asked as it is.
        assert_eq!(
            spellings("the walking dead"),
            ["the walking dead", "the walkingdead"]
        );
        assert_eq!(
            spellings("batman the long halloween"),
            ["batman the long halloween"]
        );
    }

    #[test]
    fn brackets_after_a_series_name_are_not_its_name() {
        assert_eq!(bare("Invincible (Collected Editions)"), "Invincible");
        assert_eq!(
            bare("Astonishing X-Men (2004) (Collected Editions)"),
            "Astonishing X-Men"
        );
        assert_eq!(bare("Saga"), "Saga");
        assert_eq!(bare("(Untitled)"), "(Untitled)");
    }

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
            roles: vec!["Author", "Illustrator"],
            ..lem.clone()
        };
        assert_eq!(kind(&drawn), Kind::Comic);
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

    fn comic(name: &str, readers: f64) -> SearchItem {
        let card = json!({
            "id": name.len() as i64 * 1000 + readers as i64,
            "media_type": "book", "source": "hardcover", "name": name,
            "poster_path": "/hardcover/a.jpg", "popularity": readers, "authors": ["Someone"],
        });
        SearchItem::from_value(&card, Some("book")).unwrap()
    }

    #[test]
    fn a_listed_mangas_volumes_leave_and_a_read_comic_stays() {
        let manga = vec![comic(
            "Neon Genesis Evangelion: The Shinji Ikari Raising Project",
            0.0,
        )];
        let mut found = vec![
            comic(
                "Neon Genesis Evangelion: The Shinji Ikari Raising Project, Vol. 3",
                4.0,
            ),
            comic("The Marvels Project: Birth of the Super Heroes", 8.0),
        ];
        without_manga(&mut found, &manga);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].name,
            "The Marvels Project: Birth of the Super Heroes"
        );

        // A manga called Saga takes nothing from the comic people read.
        let manga = vec![comic("Saga", 0.0)];
        let mut found = vec![comic("Saga, Vol. 1", 2072.0), comic("Saga, Vol. 13", 34.0)];
        without_manga(&mut found, &manga);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_series_named_stands_in_its_order_whatever_its_books_are_called() {
        let in_series = |name: &str, readers: f64, place: f64| {
            let mut item = comic(name, readers);
            item.series = vec![crate::tmdb::models::SeriesPlace {
                name: "Invincible".into(),
                place: Some(place),
            }];
            item
        };
        let mut found = vec![
            in_series("Invincible: Compendium, Vol. 2", 178.0, 10.0),
            in_series("Invincible, Compendium Vol. 1", 263.0, 1.0),
            in_series("Invincible, Vol. 2: Eight Is Enough", 94.0, 2.0),
            in_series("Invincible, Vol. 1: Family Matters", 232.0, 1.0),
            in_series("Invincible, Vol. 10: Who's the Boss?", 63.0, 10.0),
            comic("Invincible Iron Man, Vol. 1", 40.0),
        ];
        crate::ranking::mark(&mut found, "invincible");
        series_in_order(&mut found, "invincible");
        found.sort_by(|a, b| b.rank.unwrap().total_cmp(&a.rank.unwrap()));
        let names: Vec<&str> = found
            .iter()
            .filter(|i| !i.series.is_empty())
            .map(|i| i.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Invincible, Compendium Vol. 1",
                "Invincible, Vol. 1: Family Matters",
                "Invincible, Vol. 2: Eight Is Enough",
                "Invincible: Compendium, Vol. 2",
                "Invincible, Vol. 10: Who's the Boss?",
            ]
        );
        // No two of the series share a rank.
        let mut ranks: Vec<f64> = found
            .iter()
            .filter(|i| !i.series.is_empty())
            .filter_map(|i| i.rank)
            .collect();
        ranks.dedup();
        assert_eq!(ranks.len(), names.len());
    }

    #[test]
    fn a_comic_answers_words_run_together_or_pulled_apart() {
        let words = |t: &str| text::words(t);
        let blue = comic("Spider-Man: Blue", 139.0);
        assert!(answers(&blue, &words("spiderman")));
        assert!(answers(&blue, &words("spider man")));
        assert!(answers(
            &comic("Astonishing X-Men, Volume 1: Gifted", 135.0),
            &words("xmen")
        ));
        assert!(!answers(
            &comic("Magical Girl Raising Project, Vol. 1", 14.0),
            &words("project hail mary")
        ));
        let mut by = comic("Invincible, Vol. 1: Family Matters", 232.0);
        by.authors = vec!["Robert Kirkman".into()];
        assert!(answers(&by, &words("kirkman invincible")));
    }
}
