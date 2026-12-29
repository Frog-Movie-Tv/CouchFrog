//! Which volumes of a manga a book on its page holds. Pure.
//!
//! The plain volumes are one each. A deluxe, an omnibus or a 3-in-1 holds
//! several, and Hardcover has no field that says which: some books say it in
//! their name ("Includes Vols. 4, 5 & 6") or description ("Collects Berserk
//! volumes 7-9"), and a printing's name may say how many each holds
//! ("3-in-1", VIZBIG). A reader's ticks rest on this, so a book counts only
//! when one of those says so and nothing contradicts it. A printing that is
//! all there says it by its size as well: nine books for eighteen volumes,
//! each twice as thick as a volume, hold two each (`by_thickness`: *Monster:
//! Perfect Edition*). Nothing is worked out from averages: *Fruits Basket Collector's Edition* never says what its
//! twelve books hold, and gets no ticks.

use crate::text;
use crate::wikipedia::lists::Span;

/// The first volume a book holds and the last.
pub type Range = (i64, i64);

/// The most volumes one book is believed to hold; more is a box.
const HOLDS_MOST: i64 = 6;

/// A book as its place, name and description say it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    /// Its whole place in the series; `None` for a half.
    pub place: Option<i64>,
    pub name: String,
    pub description: String,
    /// Hardcover's `details`, which spans places for a book that covers
    /// several of its series ("27-28").
    pub details: String,
    pub pages: Option<i64>,
}

/// Digits at the start of `text`, and what follows them.
fn number(text: &str) -> Option<(i64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// The volumes a text says it holds: "Vols. 4, 5 & 6", "volumes 25–27",
/// "volumes 1, 2 and 3". One number alone is the book's own.
fn stated(said: &str) -> Option<Range> {
    let lower = said.to_lowercase();
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("vol") {
        rest = &rest[at + 3..];
        let after = rest
            .trim_start_matches(char::is_alphabetic)
            .trim_start_matches(['.', ' ', '\u{a0}']);
        let Some((first, mut tail)) = number(after) else {
            continue;
        };
        let mut last = first;
        loop {
            let next = tail.trim_start();
            let dashed = next.strip_prefix(['-', '–', '—', '‐', '−']);
            let mut listed = next;
            for joint in [",", "&", "and "] {
                listed = listed.strip_prefix(joint).unwrap_or(listed).trim_start();
            }
            let (then, whole) = match dashed {
                Some(then) => (then.trim_start(), true),
                None if listed.len() < next.len() => (listed, false),
                None => break,
            };
            match number(then) {
                Some((n, more)) if (whole && n > last) || n == last + 1 => {
                    last = n;
                    tail = more;
                }
                // "22 - 2", a name cut short, says nothing.
                Some(_) if whole => return None,
                _ => break,
            }
        }
        if last > first && last - first < HOLDS_MOST && first > 0 {
            return Some((first, last));
        }
    }
    None
}

/// How many volumes a name says each book holds: "3-in-1", VIZBIG.
pub fn in_one(name: &str) -> Option<i64> {
    let words = text::words(name);
    if words.iter().any(|w| w == "vizbig") {
        return Some(3);
    }
    words.windows(3).find_map(|w| {
        let n: i64 = w[0].parse().ok()?;
        (w[1] == "in" && w[2] == "1" && (2..=HOLDS_MOST).contains(&n)).then_some(n)
    })
}

/// Words of a printing's name that say nothing of which printing it is.
const ANY_EDITION: [&str; 8] = [
    "edition", "editions", "volume", "volumes", "the", "s", "manga", "set",
];

/// Whether a book's name says it is of this printing: "Berserk Deluxe Volume
/// 9" of "Berserk Deluxe Edition". Hardcover files other countries'
/// printings beside them (*20世紀少年 完全版*, *Berserk Max*), which split
/// the volumes their own way.
fn of_printing(name: &str, set: &str, manga: &[String]) -> bool {
    if in_one(name).is_some() {
        return true;
    }
    let words = text::words(name);
    let own: Vec<String> = manga.iter().flat_map(|n| text::words(n)).collect();
    text::words(set)
        .iter()
        .filter(|w| !own.contains(w) && !ANY_EDITION.contains(&w.as_str()))
        .any(|w| w.chars().all(char::is_alphabetic) && w != "in" && words.contains(w))
}

/// The number a book's name gives it: "…, Vol. 12", "Volume 3", else the
/// first number in it that is not the manga's own (*20th Century Boys*) or
/// the printing's (3-in-1).
fn numbered(name: &str, manga: &[String]) -> Option<i64> {
    let words = text::words(name);
    if let Some(at) = words.iter().position(|w| {
        matches!(
            w.as_str(),
            "vol" | "volume" | "tome" | "band" | "tom" | "tomo"
        )
    }) {
        if let Some(n) = words.get(at + 1).and_then(|w| w.parse().ok()) {
            return Some(n);
        }
    }
    let own: Vec<String> = manga.iter().flat_map(|n| text::words(n)).collect();
    words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !own.contains(w)
                && words.get(i + 1).is_none_or(|next| next != "in")
                && (*i == 0 || words[i - 1] != "in")
        })
        .find_map(|(_, w)| w.parse().ok())
}

/// The volumes each of a manga's plain books holds, among the `total` that
/// are known: its own, by its place, when its name carries a number. A book
/// under the bare name may be the whole work in one (*Uzumaki*).
pub fn plain(books: &[Said], manga: &[String], total: i64) -> Vec<Option<Range>> {
    let mut out: Vec<Option<Range>> = books
        .iter()
        .map(|book| {
            let place = book.place.filter(|p| *p > 0)?;
            // One that covers several places says so.
            let details = book.details.replace(['–', '—'], "-");
            if let Some((from, to)) = details.split_once('-') {
                let range = (from.trim().parse().ok()?, to.trim().parse().ok()?);
                return (range.0 == place && range.1 > place).then_some(range);
            }
            (in_one(&book.name).is_none() && numbered(&book.name, manga).is_some())
                .then_some((place, place))
        })
        .collect();
    fill(books, &mut out, 1);
    // A series numbered far past the manga's volumes counts something else:
    // chapters, or another country's thinner books.
    let past = books
        .iter()
        .filter_map(|b| b.place)
        .filter(|p| *p > total)
        .count();
    let over = past > 3;
    out.into_iter()
        .map(|r| r.filter(|(_, last)| !over && *last <= total))
        .collect()
}

/// How many pages a book of a set has, the middle one of those that say; not
/// when most say nothing. Pure.
pub fn pages(books: &[Said]) -> Option<i64> {
    let mut known: Vec<i64> = books.iter().filter_map(|b| b.pages).collect();
    known.sort_unstable();
    (known.len() * 2 > books.len()).then(|| known[known.len() / 2])
}

/// How many volumes each book of a finished printing holds, by its size: its
/// books are all there, share the manga's volumes out evenly, and are as
/// much thicker than one of them (`thick`, in pages). Either alone proves
/// little: six books of a nine-book printing would share eighteen volumes by
/// three. Pure.
fn by_thickness(books: &[Said], total: i64, thick: Option<i64>) -> Option<i64> {
    let count = books.len() as i64;
    let in_order = books
        .iter()
        .zip(1..)
        .all(|(book, place)| book.place == Some(place));
    if count < 2 || !in_order || total % count != 0 {
        return None;
    }
    let each = total / count;
    let times = pages(books)? as f64 / thick? as f64;
    let near = (each as f64 * 0.8)..=(each as f64 * 1.3);
    ((2..=HOLDS_MOST).contains(&each) && near.contains(&times)).then_some(each)
}

/// The volumes each book of another printing holds, among the `total` that
/// are known; `whole` when that is all of them, `thick` how many pages one
/// of them has. A book nothing tells of is `None`.
pub fn printing(
    set: &str,
    books: &[Said],
    manga: &[String],
    total: i64,
    whole: bool,
    thick: Option<i64>,
) -> Vec<Option<Range>> {
    let says: Vec<Option<Range>> = books
        .iter()
        .map(|b| stated(&b.name).or_else(|| stated(&b.description)))
        .collect();
    let at = |place: i64, each: i64| ((place - 1) * each + 1, place * each);
    // How many volumes each holds: by the printing's name, by the books'
    // names, or by two books whose own words fit one count.
    let each = in_one(set)
        .or_else(|| books.iter().find_map(|b| in_one(&b.name)))
        .or_else(|| {
            (2..=HOLDS_MOST).find(|n| {
                books
                    .iter()
                    .zip(&says)
                    .filter(|(b, says)| b.place.is_some_and(|p| **says == Some(at(p, *n))))
                    .count()
                    >= 2
            })
        })
        .or_else(|| by_thickness(books, total, thick.filter(|_| whole)));
    // *Dragon Ball VIZBIG* starts its numbers over at its sixth book, and
    // the one before holds four volumes: from there only what is said counts.
    let starts_over = books.iter().any(|b| {
        of_printing(&b.name, set, manga)
            && b.place
                .zip(numbered(&b.name, manga))
                .is_some_and(|(place, own)| place != own)
    });
    let mut out: Vec<Option<Range>> = books
        .iter()
        .zip(&says)
        .map(|(book, says)| {
            let place = book.place.filter(|p| *p > 0)?;
            let Some(each) = each else {
                return *says;
            };
            let due = at(place, each);
            match says {
                Some(said) if *said == due => Some(due),
                // The last book of a manga that is over may hold fewer.
                Some(said) if whole && said.0 == due.0 && said.1 == total => Some(*said),
                Some(_) => None,
                None => (!starts_over
                    && of_printing(&book.name, set, manga)
                    && numbered(&book.name, manga).is_none_or(|n| n == place))
                .then_some(due),
            }
        })
        .collect();
    if let Some(each) = each {
        fill(books, &mut out, each);
    }
    // In order, or somebody's words are of something else.
    let mut last = 0;
    for range in out.iter_mut() {
        match range {
            Some((first, to)) if *first > last => {
                last = *to;
                if whole && *first <= total {
                    *to = (*to).min(total);
                }
            }
            _ => *range = None,
        }
    }
    out.into_iter()
        .map(|r| r.filter(|(_, last)| *last <= total))
        .collect()
}

/// Books nothing tells of, between two that are told, when just enough
/// volumes are left between those for `each` to hold as many.
fn fill(books: &[Said], out: &mut [Option<Range>], each: i64) {
    let told: Vec<(i64, Range)> = books
        .iter()
        .zip(out.iter())
        .filter_map(|(b, r)| Some((b.place?, (*r)?)))
        .collect();
    for (book, range) in books.iter().zip(out.iter_mut()) {
        let (None, Some(place)) = (*range, book.place) else {
            continue;
        };
        let before = told.iter().rev().find(|(p, _)| *p < place);
        let after = told.iter().find(|(p, _)| *p > place);
        if let (Some((p, (_, x))), Some((q, (y, _)))) = (before, after) {
            if y - 1 - x == each * (q - p - 1) {
                let first = x + (place - p - 1) * each + 1;
                *range = Some((first, first + each - 1));
            }
        }
    }
}

/// A printing's books in order, with one Hardcover does not list put back
/// where only one is missing between two others: it can hold nothing but the
/// chapters between them. Vagabond's 2-in-1 lists 11 and 13, and a reader of
/// 15 was told of "volumes 1–11, 13–15".
pub fn with_the_missing(mut books: Vec<Span>) -> Vec<Span> {
    books.sort_by_key(|b| b.volume);
    let missing: Vec<Span> = books
        .windows(2)
        .filter(|w| w[1].volume == w[0].volume + 2 && w[1].first > w[0].last + 1)
        .map(|w| Span {
            volume: w[0].volume + 1,
            first: w[0].last + 1,
            last: w[1].first - 1,
        })
        .collect();
    books.extend(missing);
    books.sort_by_key(|b| b.volume);
    books
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(place: i64, name: &str, description: &str) -> Said {
        Said {
            place: Some(place),
            name: name.into(),
            description: description.into(),
            details: place.to_string(),
            pages: None,
        }
    }

    fn of(name: &str) -> Vec<String> {
        vec![name.into()]
    }

    #[test]
    fn the_volumes_a_book_names_are_read() {
        assert_eq!(stated("Vol. 2: Includes Vols. 4, 5 & 6"), Some((4, 6)));
        assert_eq!(stated("includes volumes 7, 8, & 9."), Some((7, 9)));
        assert_eq!(
            stated("Collects Berserk volumes 25–27, incl."),
            Some((25, 27))
        );
        assert_eq!(stated("a collection of volumes 10 - 12!"), Some((10, 12)));
        assert_eq!(stated("contains volumes 16, 17 and 18."), Some((16, 18)));
        assert_eq!(stated("Vol. 25: Includes vols. 73-74"), Some((73, 74)));
        assert_eq!(stated("Berserk vols. 31–33"), Some((31, 33)));
        assert_eq!(stated("a collection of volumes 22 - 2"), None);
        assert_eq!(stated("Berserk Deluxe Volume 9"), None);
        assert_eq!(stated("In this volume Musashi seeks out"), None);
        assert_eq!(stated("Volumes 1-16"), None);
    }

    #[test]
    fn a_3_in_1_holds_three_each() {
        let name = |n: i64| format!("Vagabond (Omnibus), Vol. {n}");
        let mut books: Vec<Said> = (1..=11).map(|n| book(n, &name(n), "")).collect();
        books.push(book(12, "Vagabond (VIZBIG Edition), Vol. 12", ""));
        let held = printing("Vagabond Omnibus", &books, &of("Vagabond"), 37, false, None);
        assert_eq!(held[0], Some((1, 3)));
        assert_eq!(held[11], Some((34, 36)));
        // Not known yet how far a volume past the list reaches.
        let held = printing("Vagabond Omnibus", &books, &of("Vagabond"), 35, false, None);
        assert_eq!(held[11], None);
        // A manga that is over: its last book holds what is left.
        let held = printing("Vagabond Omnibus", &books, &of("Vagabond"), 35, true, None);
        assert_eq!(held[11], Some((34, 35)));
    }

    #[test]
    fn a_deluxe_is_known_by_what_some_of_its_books_say() {
        let books = [
            book(
                1,
                "Berserk Deluxe Edition, Vol. 1",
                "the first three volumes",
            ),
            book(2, "Berserk Deluxe Edition Volume 2", ""),
            book(
                3,
                "Berserk Deluxe Edition Volume 3",
                "Collects Berserk volumes 7-9.",
            ),
            book(
                4,
                "Berserk Deluxe Edition Volume 4",
                "Collects Berserk volumes 10-12.",
            ),
        ];
        let held = printing(
            "Berserk Deluxe Edition",
            &books,
            &of("Berserk"),
            42,
            false,
            None,
        );
        assert_eq!(held[0], Some((1, 3)));
        assert_eq!(held[3], Some((10, 12)));
        // One book's word is not a rule for the others.
        let held = printing(
            "Berserk Deluxe Edition",
            &books[..3],
            &of("Berserk"),
            42,
            false,
            None,
        );
        assert_eq!(held, [None, None, Some((7, 9))]);
    }

    #[test]
    fn a_printing_that_says_nothing_gets_nothing() {
        let books: Vec<Said> = (1..=12)
            .map(|n| {
                book(
                    n,
                    &format!("Fruits Basket Collector's Edition, Vol. {n}"),
                    "",
                )
            })
            .collect();
        let held = printing(
            "Fruits Basket Collector's Edition",
            &books,
            &of("Fruits Basket"),
            23,
            true,
            None,
        );
        assert!(held.iter().all(Option::is_none));
    }

    #[test]
    fn a_finished_printing_twice_as_thick_holds_two_each() {
        let of_pages = |count: i64, pages: i64| -> Vec<Said> {
            (1..=count)
                .map(|n| Said {
                    pages: Some(pages),
                    ..book(n, &format!("Monster: Perfect Edition, Vol. {n}"), "")
                })
                .collect()
        };
        let held = |books: &[Said], whole: bool, thick: Option<i64>| {
            let set = "Monster: Perfect Edition";
            printing(set, books, &of("Monster"), 18, whole, thick)
        };
        let all = held(&of_pages(9, 420), true, Some(208));
        assert_eq!((all[0], all[8]), (Some((1, 2)), Some((17, 18))));
        let nothing = |held: Vec<Option<Range>>| held.iter().all(Option::is_none);
        // Six of the nine are out: they share the volumes evenly as well.
        assert!(nothing(held(&of_pages(6, 420), true, Some(208))));
        // More volumes are coming, or nobody says how thick they are.
        assert!(nothing(held(&of_pages(9, 420), false, Some(208))));
        assert!(nothing(held(&of_pages(9, 420), true, None)));
        assert!(nothing(held(&of_pages(8, 420), true, Some(208))));
    }

    #[test]
    fn another_countrys_books_and_a_wrong_word_are_left_out() {
        let books = [
            book(1, "20世紀少年 完全版 1", ""),
            book(5, "20th Century Boys: Édition Deluxe, Tome 05", ""),
        ];
        let set = "20th Century Boys (2-in-1 Omnibus)";
        let held = printing(set, &books, &of("20th Century Boys"), 22, true, None);
        assert_eq!(held, [None, None]);
        // Hardcover's second Skip Beat! says 3 to 5; its neighbours leave 4
        // to 6 for it.
        let name = |n: i64, says: &str| {
            book(
                n,
                &format!("Skip Beat! (3-in-1 Edition), Vol. {n}: Includes vols. {says}"),
                "",
            )
        };
        let books = [
            name(1, "1, 2 & 3"),
            name(2, "3, 4 & 5"),
            name(3, "7, 8 & 9"),
        ];
        let set = "Skip·Beat!, (3-in-1 Edition)";
        let held = printing(set, &books, &of("Skip Beat!"), 48, false, None);
        assert_eq!(held, [Some((1, 3)), Some((4, 6)), Some((7, 9))]);
    }

    #[test]
    fn numbers_that_start_over_leave_only_what_is_said() {
        let books = [
            book(
                1,
                "Dragon Ball VIZBIG Edition, Vol. 1",
                "contains volumes 1-3, bonus",
            ),
            book(
                2,
                "Dragon Ball VIZBIG Edition, Vol. 2",
                "contains volumes 4-6",
            ),
            book(3, "Dragon Ball VIZBIG Edition, Vol. 3", ""),
            book(
                4,
                "Dragon Ball VIZBIG Edition, Vol. 4",
                "a collection of volumes 10 - 12!",
            ),
            book(5, "Dragon Ball VIZBIG Edition, Vol. 5", ""),
            book(6, "Dragon Ball Z VIZBIG Edition, Vol. 1", ""),
            book(
                13,
                "Dragon Ball Z VIZBIG Edition, Vol. 8",
                "a collection of volumes 22 - 24",
            ),
        ];
        let set = "Dragon Ball VIZBIG Edition";
        let held = printing(set, &books, &of("Dragon Ball"), 42, true, None);
        assert_eq!(held[2], Some((7, 9)));
        assert_eq!(held[3], Some((10, 12)));
        assert_eq!(held[4..], [None, None, None]);
    }

    #[test]
    fn a_plain_volume_is_its_place() {
        let mut two = book(27, "Vagabond (2-in-1 Omnibus), Vol. 14", "");
        two.details = "27-28".into();
        let books = [
            book(1, "Vagabond, Vol. 1", ""),
            book(17, "Vagabond #17", ""),
            two,
            book(40, "Vagabond, Volume 40", ""),
        ];
        assert_eq!(
            plain(&books, &of("Vagabond"), 37),
            [Some((1, 1)), Some((17, 17)), Some((27, 28)), None]
        );
        // The whole work under its bare name.
        let books = [book(1, "Uzumaki", ""), book(2, "Uzumaki, Vol. 2", "")];
        assert_eq!(plain(&books, &of("Uzumaki"), 3), [None, Some((2, 2))]);
        // A name with a number of its own.
        let books = [
            book(1, "20th Century Boys", ""),
            book(2, "20th Century Boys, Band 2", ""),
        ];
        assert_eq!(
            plain(&books, &of("20th Century Boys"), 22),
            [None, Some((2, 2))]
        );
        // Far more books than volumes: another country's.
        let books: Vec<Said> = (1..=38)
            .map(|n| book(n, &format!("Akira {n}"), ""))
            .collect();
        assert!(plain(&books, &of("Akira"), 6).iter().all(Option::is_none));
    }

    #[test]
    fn one_book_missing_between_two_holds_what_lies_between() {
        let span = |volume, first, last| Span {
            volume,
            first,
            last,
        };
        assert_eq!(
            with_the_missing(vec![span(1, 1, 20), span(3, 41, 60), span(6, 101, 120)]),
            [
                span(1, 1, 20),
                span(2, 21, 40),
                span(3, 41, 60),
                span(6, 101, 120)
            ]
        );
        // Nothing lies between them: the printing skips a number.
        let whole = vec![span(1, 1, 20), span(3, 21, 40)];
        assert_eq!(with_the_missing(whole.clone()), whole);
    }
}
