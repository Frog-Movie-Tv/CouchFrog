//! Which of the books Hardcover files at one place of a series stands there.
//!
//! Readers file any printing in any language under a series: the third place
//! of *Monster: Perfect Edition* holds VIZ's volume, a French one and a
//! Polish one, and the fifth of the plain *Monster* the Perfect Edition's
//! *third*. The page shows one book a place, in English, of the printing the
//! series is, in its English printing's cover (`one_per_place`, `cover`).

use serde_json::Value;

use super::{audio_drama, cover_path, number, spans};
use crate::text;

/// Pixels across under which a cover is a thumbnail, taken only when there
/// is no other.
const COVER_LEAST: i64 = 200;

/// Words that name a printing other than the plain volumes.
const PRINTING: [&str; 13] = [
    "perfect",
    "deluxe",
    "omnibus",
    "vizbig",
    "kanzenban",
    "kazenban",
    "collector",
    "collectors",
    "definitive",
    "master",
    "prestige",
    "anniversary",
    "maximum",
];

/// What a book's editions say of its language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tongue {
    /// Only printings in languages Frog does not read out.
    Foreign,
    /// Nobody says, or only its own country's printing.
    Unsaid,
    English,
}

/// The languages a book of a series came out in (`SERIES_SETS`' `english`
/// and `foreign`). An answer without them says nothing.
pub fn tongue(book: &Value) -> Tongue {
    let any = |of: &str| book[of].as_array().is_some_and(|e| !e.is_empty());
    if any("english") {
        Tongue::English
    } else if any("foreign") && !any("original") {
        Tongue::Foreign
    } else {
        Tongue::Unsaid
    }
}

/// A book's cover: its English printing's, since the book itself wears the
/// most read printing's, whatever its language; a thumbnail only when
/// nothing larger is there.
pub fn cover(book: &Value) -> Option<String> {
    let own = &book["cached_image"];
    let english: Vec<&Value> = book["english"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| &e["cached_image"])
        .filter(|i| cover_path(i["url"].as_str()).is_some())
        .collect();
    let small = |i: &Value| i["width"].as_i64().is_some_and(|w| w < COVER_LEAST);
    let best = if english.iter().any(|i| i["url"] == own["url"]) && !small(own) {
        own
    } else {
        english
            .iter()
            .find(|i| !small(i))
            .or(english.first())
            .copied()
            .unwrap_or(own)
    };
    cover_path(best["url"].as_str())
}

/// The name of a book's English printing, when Hardcover has one.
pub fn english_name(book: &Value) -> Option<&str> {
    book["english"]
        .as_array()?
        .iter()
        .find_map(|e| e["title"].as_str().filter(|t| !t.trim().is_empty()))
}

/// Whether a book at a place of a series is another printing's: named for
/// one the series is not ("Monster: Perfect Edition, Vol. 3" among the plain
/// volumes), or by another number than its place.
fn strays(name: &str, series: &str, place: f64) -> bool {
    let (words, series) = (text::words(name), text::words(series));
    let other = words
        .iter()
        .any(|w| PRINTING.contains(&w.as_str()) && !series.contains(w));
    let numbered = words
        .iter()
        .position(|w| w == "vol" || w == "volume")
        .and_then(|at| words.get(at + 1)?.parse::<f64>().ok());
    other || numbered.is_some_and(|n| n != place)
}

/// The entries of a series (`SERIES_SETS`' answer), one for each place in
/// reading order, as (place, entry). For Berserk's first place Hardcover has
/// volume 1 (798 readers), the Deluxe Edition's first book, which holds
/// volumes 1 to 3 (266), and two German omnibuses.
///
/// A place keeps, in this order of what matters: one in English, one of the
/// printing the series is, one with a cover, one that is that place alone
/// and not several, the most read. A book needs a reader, and is neither an
/// audio drama nor a second record of another book.
pub fn one_per_place(series: &Value) -> Vec<(f64, &Value)> {
    type Worth = (Tongue, bool, bool, bool, i64);
    let of = series["name"].as_str().unwrap_or("");
    let mut out: Vec<(f64, Worth, &Value)> = Vec::new();
    for entry in series["books"].as_array().into_iter().flatten() {
        let book = &entry["book"];
        let (Some(place), Some(_), Some(name)) = (
            entry["position"].as_f64().filter(|p| *p >= 0.0),
            number(&book["id"]),
            book["title"].as_str().filter(|t| !t.trim().is_empty()),
        ) else {
            continue;
        };
        let readers = book["users_count"].as_i64().unwrap_or(0);
        if audio_drama(name) || readers < 1 || number(&book["canonical_id"]).is_some() {
            continue;
        }
        let worth = (
            tongue(book),
            !strays(name, of, place),
            cover(book).is_some(),
            !spans(entry),
            readers,
        );
        match out.iter_mut().find(|kept| kept.0 == place) {
            Some(kept) if kept.1 < worth => *kept = (place, worth, entry),
            Some(_) => {}
            None => out.push((place, worth, entry)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter()
        .map(|(place, _, entry)| (place, entry))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(place: i64, name: &str, readers: i64, langs: &[&str], pictured: bool) -> Value {
        let url = |of: &str| format!("https://assets.hardcover.app/edition/{of}/{readers}.jpg");
        let picture = |of: &str| {
            if pictured {
                json!({ "url": url(of), "width": 349 })
            } else {
                json!({})
            }
        };
        let some = |yes: bool| if yes { json!([{ "id": 1 }]) } else { json!([]) };
        json!({ "position": place, "details": place.to_string(), "compilation": false, "book": {
            "id": readers + place * 1000, "title": name, "users_count": readers,
            "cached_image": picture("own"),
            "english": if langs.contains(&"en") {
                json!([{ "title": name, "cached_image": picture("english") }])
            } else { json!([]) },
            "foreign": some(langs.iter().any(|l| !matches!(*l, "en" | "ja"))),
            "original": some(langs.contains(&"ja")),
        } })
    }

    fn names(series: &Value) -> Vec<&str> {
        one_per_place(series)
            .into_iter()
            .map(|(_, e)| e["book"]["title"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn a_place_is_its_english_volume() {
        let series = json!({ "name": "Monster: Perfect Edition", "books": [
            entry(6, "Monster #6", 90, &["pl"], true),
            entry(6, "Monster: Perfect Edition, Vol. 6", 55, &["es", "en"], false),
            entry(9, "Monster #9", 1, &["pl"], true),
        ] });
        // English before a picture; what only came out abroad when nothing
        // else did.
        assert_eq!(
            names(&series),
            ["Monster: Perfect Edition, Vol. 6", "Monster #9"]
        );
    }

    #[test]
    fn another_printing_s_volume_is_not_the_plain_one() {
        let series = json!({ "name": "Naoki Urasawa's Monster", "books": [
            entry(5, "Monster: Perfect Edition, Vol. 3", 81, &["en"], true),
            entry(5, "Naoki Urasawa's Monster, Volume 5: After the Carnival", 50, &["en"], true),
            entry(7, "Monster, Volume 4", 70, &["en"], true),
            entry(7, "Naoki Urasawa's Monster, Volume 7: Richard", 51, &["en"], true),
        ] });
        assert_eq!(
            names(&series),
            [
                "Naoki Urasawa's Monster, Volume 5: After the Carnival",
                "Naoki Urasawa's Monster, Volume 7: Richard"
            ]
        );
    }

    #[test]
    fn a_volume_wears_its_english_cover() {
        let book = &entry(1, "Monster, Vol. 1", 94, &["es", "en"], true)["book"];
        assert_eq!(
            cover(book).as_deref(),
            Some("/hardcover/edition/english/94.jpg")
        );
        let mut thumbnail = book.clone();
        thumbnail["english"][0]["cached_image"]["width"] = 90.into();
        thumbnail["english"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "title": "x", "cached_image":
                { "url": "https://assets.hardcover.app/edition/large/1.jpg", "width": 400 } }));
        assert_eq!(
            cover(&thumbnail).as_deref(),
            Some("/hardcover/edition/large/1.jpg")
        );
        let foreign = &entry(1, "Monster #1", 5, &["pl"], true)["book"];
        assert_eq!(
            cover(foreign).as_deref(),
            Some("/hardcover/edition/own/5.jpg")
        );
        assert_eq!(tongue(foreign), Tongue::Foreign);
    }
}
