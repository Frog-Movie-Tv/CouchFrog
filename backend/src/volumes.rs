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
//! Known limits: Hardcover's series do not say their language, so a
//! translated edition whose name is the manga's plus edition words lists
//! too (the German *Berserk Master Edition*), and a manga Frog knows only
//! by a name Hardcover does not use (its romaji, when Hardcover files the
//! English one) finds nothing.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::time::timeout;

use crate::error::AppResult;
use crate::state::AppState;
use crate::text;

/// How long a request waits for the lookup before answering `pending`.
const WAIT: Duration = Duration::from_millis(1500);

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
        let authors = detail["created_by"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .map(str::to_string)
            .collect();
        Manga { names, authors }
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
const EDITION_WORDS: [&str; 30] = [
    "edition",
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

/// The series that are a manga's sets, by id, in the order they are
/// listed: its own volumes, then its other printings, the most read first.
/// Pure.
///
/// A series counts when its name is the manga's or the manga's and edition
/// words (`fit`), it holds a book, and it may be by the same maker. Two
/// series of one name are one set, the better read: Hardcover has "Vagabond
/// Definitive Edition" twice, and four series called "Invincible".
pub fn choose(found: &[Series], manga: &Manga) -> Vec<i64> {
    let mut fits: Vec<(Fit, &Series)> = found
        .iter()
        .filter(|s| s.books > 0 && same_maker(s, manga))
        .filter_map(|s| {
            let best = manga.names.iter().filter_map(|n| fit(&s.name, n)).min()?;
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

/// One volume, as the page draws it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Book {
    /// Its place in the set: 1, 2, 3; a half for a book between two.
    pub position: f64,
    pub name: String,
    /// Its cover as an image path Frog serves (`/hardcover/…`), the form a
    /// Hardcover book's `poster_path` has.
    pub cover: String,
    pub hardcover_id: i64,
    pub year: Option<i64>,
}

/// One printing of a manga: its plain volumes, or an edition.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Set {
    pub name: String,
    pub books: Vec<Book>,
}

/// What a manga's page is answered.
#[derive(Debug, Default, Serialize)]
pub struct Volumes {
    /// Hardcover is still being asked: ask again.
    pub pending: bool,
    pub sets: Vec<Set>,
}

/// The sets from Hardcover's series (`hardcover::series_sets`' answer), in
/// the order `chosen` gives, one book for each place. A series with no book
/// left (no cover, nobody has shelved one) is no set. Pure.
pub fn sets(data: &Value, chosen: &[i64]) -> Vec<Set> {
    let all = data["series"].as_array();
    chosen
        .iter()
        .filter_map(|id| {
            let series = all?.iter().find(|s| s["id"].as_i64() == Some(*id))?;
            // A book Hardcover files at two places of one series is listed
            // once, at its first: the page keys its covers by the book.
            let mut listed: Vec<i64> = Vec::new();
            let books: Vec<Book> = crate::hardcover::one_per_place(&series["books"])
                .into_iter()
                .filter_map(|(position, entry)| {
                    let book = &entry["book"];
                    let id = book["id"].as_i64()?;
                    if listed.contains(&id) {
                        return None;
                    }
                    listed.push(id);
                    Some(Book {
                        position,
                        name: crate::openlibrary::tidy(book["title"].as_str()?),
                        cover: crate::hardcover::cover_path(book["cached_image"]["url"].as_str())?,
                        hardcover_id: id,
                        year: book["release_year"].as_i64().filter(|y| *y > 0),
                    })
                })
                .collect();
            let name = series["name"].as_str()?.trim().to_string();
            (!books.is_empty()).then_some(Set { name, books })
        })
        .collect()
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
    let chosen = choose(&found, manga);
    let Some(data) = crate::hardcover::series_sets(state, &chosen, false).await? else {
        return Ok(Vec::new());
    };
    Ok(sets(&data, &chosen))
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

/// A title's volumes for its page. Empty for anything but a manga and
/// without Hardcover's key; `pending` while Hardcover is being asked. When
/// Hardcover fails the cause is logged and the page gets no sets, as a
/// book search falls back without it.
pub async fn of(state: &AppState, title_id: i64) -> AppResult<Volumes> {
    let row = crate::catalog::get_title(&state.pool, title_id).await?;
    if row.kind != "manga" || !crate::hardcover::enabled(state) {
        return Ok(Volumes::default());
    }
    let pending = Volumes {
        pending: true,
        sets: Vec::new(),
    };
    let Some(looking) = Looking::start(title_id) else {
        return Ok(pending);
    };
    let owned = state.clone();
    let task = tokio::spawn(async move {
        let _looking = looking;
        let (row, detail) = crate::catalog::load(&owned, title_id).await?;
        for_manga(&owned, &Manga::of(&row.name, &detail)).await
    });
    match timeout(WAIT, task).await {
        Ok(Ok(Ok(sets))) => Ok(Volumes {
            pending: false,
            sets,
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
        };
        assert_eq!(choose(&found, &manga), [2]);
        // Nobody known to have made it: the best read stands, once.
        let unknown = Manga {
            names: vec!["Invincible".into()],
            authors: Vec::new(),
        };
        assert_eq!(choose(&found, &unknown), [1]);
    }
}
