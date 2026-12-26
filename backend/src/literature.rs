//! What counts as a book worth listing: literature, and nothing that only
//! borrows a book's name.
//!
//! A book search answers with far more than books people read. For "go set a
//! watchman" Open Library gave Harper Lee's novel, her biography, and then
//! nineteen summaries, trivia booklets, a teaching guide and CliffsNotes; for
//! "coloring book" 24 print-on-demand titles with up to 539 "editions" each.
//! `judge` says of one book whether it is listed and, if not, why; `screen`
//! applies that to a list and keeps one card per work.
//!
//! It is written against plain values (`Book`), not a provider's JSON. What a
//! book is (`not_literature`) is asked of Open Library's and Hardcover's
//! alike; what is wrong with a record (`poor_record`: 7's three by a word in
//! the name, 9 and 10) only of Open Library's, where anyone may add one
//! (docs/RULES.md). Every rule is tested
//! on answers recorded from the provider (`tests/fixtures/books`).
//!
//! # The rules, and why each exists
//!
//! Kept: fiction, poetry, drama, and nonfiction written to be read
//! (biography, history, essays, criticism, popular science, travel), Western
//! graphic novels included. Left out, in this order:
//!
//! 1. **Not a book** (`Why::NotABook`): the edition is a film, a calendar,
//!    a map, a game or sheet music. Open Library lists the DVD of *Batman:
//!    Year One* between the books.
//! 2. **Activity and low-content books** (`Why::Activity`): coloring books,
//!    workbooks, word searches, blank journals and planners. Nothing in them
//!    is read.
//! 3. **Sets** (`Why::Set`): several books sold as one, which is a product
//!    and not a book: box sets, "3 Books Collection Set", "Books 1-3", a
//!    name that is two names with a slash between (*The Passenger / Stella
//!    Maris*). A search for *Fourth Wing* listed the whole Empyrean series
//!    as a card beside the novel. Each book in a set is listed on its own.
//!    A trilogy that is read as one book (*The Lord of the Rings*, *The New
//!    York Trilogy*) is not a set: nothing in its name sells it as one.
//! 4. **Companions** (`Why::Companion`): summaries, study guides, CliffsNotes,
//!    SparkNotes, teaching guides, casebooks. They carry the name of the
//!    book they are about, so they crowd every named search for it. `screen`
//!    adds the ones only a list can show: a book whose name holds a listed
//!    book's name and its author's (*Samuel Beckett's Waiting for Godot*,
//!    by somebody else).
//! 5. **Test preparation** (`Why::TestPrep`): SAT, GRE and exam books, and
//!    anything from a house that publishes only those. Reissued every year,
//!    read by nobody for its own sake.
//! 6. **Textbooks and study aids by subject** (`Why::Textbook`): the provider
//!    files it under Textbooks or Study guides. A classic is filed there too,
//!    because its school editions are (Hamlet, Julius Caesar and Pride and
//!    Prejudice all are), so this rule never applies to a work that is also
//!    filed as fiction, drama or poetry.
//! 7. **Proceedings, government documents, catalogs, periodicals**
//!    (`Why::Proceedings`, `Government`, `Catalog`, `Periodical`): records,
//!    not reading. The three that go by a word in the name only apply to a
//!    book hardly anyone has logged, since *The Canterbury Tales* is no
//!    proceedings and the *Whole Earth Catalog* is a book.
//! 8. **Manga, manhwa, manhua and light novels** (`Why::Manga`): AniList has
//!    them, with chapters and volumes, under Manga; here they would be listed
//!    twice. By subject, or by a publisher that prints only those.
//!    **Comics** (`Why::Comic`) go the same way to Metron, under Comics: by a
//!    house that prints only comics (DC, Marvel, Image, Dark Horse Comics…).
//!    Not by "Graphic novels": Open Library gathers a work's subjects from
//!    all its editions, and *The Hobbit* has a graphic novel among them. By
//!    the subjects no novel's edition brings: the New York Times' graphic
//!    books lists, the superheroes comics category, a comics character.
//! 9. **Filler** (`Why::Filler`): from a print-on-demand imprint and hardly
//!    logged by anyone, or with more "editions" than readers. A self-published
//!    book people do read (fifty logs) is a book like any other. Also a
//!    record named for how it is bound ("Paperback - The Silent Patient"):
//!    a shop's listing of somebody else's book, however many logged it by
//!    mistake.
//! 10. **Unread** (`Why::Unread`): nobody has logged or rated it, and it has
//!     been printed once or twice. Most are a second record of a book listed
//!     above them. `screen` keeps one when it is exactly the name typed and
//!     no listed book has that name, so a small press's book can still be
//!     found by its name. A book with three editions or more is published
//!     for real, whatever its record counts: Cormac McCarthy's *The
//!     Passenger* stood at no logs and fourteen editions.
//!
//! A book already on the viewer's bookshelf is never left out, as everywhere
//! else in search.
//!
//! # One card per work
//!
//! A provider lists the same novel several times (five records of *The Great
//! Gatsby*, two of *Go Set a Watchman*). After the rules, books with the same
//! name and first author are one: the most read stays, with a cover before
//! without. Edition words ("deluxe edition", "a novel") and a closing bracket
//! ("(Wing and Claw Collection)") are not part of a name. Year is not asked: a reissue has another year and is the same work
//! (two records of *Sapiens*, 2011 and 2015). What that costs is known: Open
//! Library files several of Frank Miller's books as plain "Batman", and they
//! become one card. Each is still found by its own name, which the edition
//! carries (`openlibrary::english_name`).
//!
//! # Known limits
//!
//! A textbook the provider does not file as one stays (Spivak's *Calculus*
//! has the single subject "Calculus"). Children's readers and travel guides
//! are books and stay.

use crate::text::{self, Closeness};
use crate::tmdb::models::SearchItem;

/// A book as the rules see it, whoever lists it.
#[derive(Debug, Default, Clone)]
pub struct Book<'a> {
    /// Every name it goes by: the work's and its edition's.
    pub names: Vec<&'a str>,
    pub authors: Vec<&'a str>,
    /// What the provider files it under.
    pub subjects: Vec<&'a str>,
    pub publishers: Vec<&'a str>,
    /// The edition's form, as written: "Paperback", "[videorecording]".
    pub formats: Vec<&'a str>,
    /// People who have logged it (want to read, reading, read).
    pub readers: i64,
    /// People who have rated it.
    pub rated: i64,
    /// Editions listed. Print-on-demand filler has hundreds.
    pub editions: i64,
}

/// Why a book is not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    NotABook,
    Activity,
    Set,
    Companion,
    TestPrep,
    Textbook,
    Proceedings,
    Government,
    Catalog,
    Periodical,
    Manga,
    Comic,
    Filler,
    Unread,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::NotABook => "not-a-book",
            Why::Activity => "activity",
            Why::Set => "set",
            Why::Companion => "companion",
            Why::TestPrep => "test-prep",
            Why::Textbook => "textbook",
            Why::Proceedings => "proceedings",
            Why::Government => "government",
            Why::Catalog => "catalog",
            Why::Periodical => "periodical",
            Why::Manga => "manga",
            Why::Comic => "comic",
            Why::Filler => "filler",
            Why::Unread => "unread",
        }
    }
}

/// Forms that are not a book to read.
const NOT_BOOKS: [&str; 13] = [
    "videorecording",
    "stationery",
    "dvd",
    "blu ray",
    "vhs",
    "calendar",
    "poster",
    "map",
    "cd rom",
    "video game",
    "board game",
    "sheet music",
    "score",
];

/// Forms a book is printed or sold in. A work with one of these among its
/// editions is a book, whatever else was made of it: *1984* has 731
/// editions and one of them is a CD-ROM, which left Orwell's novel out of
/// its own search.
const BOOK_FORMS: [&str; 9] = [
    "paperback",
    "hardcover",
    "hardback",
    "ebook",
    "kindle edition",
    "library binding",
    "board book",
    "epub",
    "pocket book",
];

/// Subjects that say the same of a work: the film's music is no book.
const NOT_BOOK_SUBJECTS: [&str; 5] = [
    "scores",
    "piano music",
    "sheet music",
    "motion picture music",
    "vocal scores",
];

/// Names of books with nothing in them to read.
const ACTIVITY: [&str; 26] = [
    "coloring book",
    "colouring book",
    "coloring books",
    "coloring pages",
    "color by number",
    "colour by number",
    "activity book",
    "sticker book",
    "word search",
    "sudoku",
    "crossword",
    "crosswords",
    "puzzle book",
    "dot to dot",
    "workbook",
    "composition notebook",
    "lined notebook",
    "lined journal",
    "blank journal",
    "daily planner",
    "weekly planner",
    "log book",
    "logbook",
    "sketchbook",
    "address book",
    "password book",
];

/// Names of several books sold as one.
const SETS: [&str; 22] = [
    "box set",
    "boxed set",
    "boxset",
    "collection set",
    "books collection",
    "book collection set",
    "books set",
    "book set",
    "books box",
    "book box",
    "book bundle",
    "books bundle",
    "series set",
    "series collection",
    "complete series",
    "trilogy set",
    "trilogy collection",
    "trilogy box",
    "gift set",
    "slipcase",
    "volume set",
    "volumes set",
];

/// What a provider files a set under.
const SET_SUBJECTS: [&str; 3] = ["book set", "box set", "boxed set"];

/// A count written out, as sets do: "Books One to Four".
const COUNTED: [&str; 11] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "twelve",
];

/// Whether a name counts books: "Books 1-3", "Books 1 to 4", "Books One to
/// Four", "Set of 2 Books", "3 Books Collection", "5 Book Set". `spaced` is
/// the name folded.
fn counts_books(spaced: &str) -> bool {
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let number = |w: &str| {
        (!w.is_empty() && w.len() <= 2 && w.chars().all(|c| c.is_ascii_digit()))
            || COUNTED.contains(&w)
    };
    let books = |w: &str| matches!(w, "books" | "novels");
    words.windows(3).any(|w| {
        // "books 1 3", "books 1 to 3" reads as "books 1 to".
        (books(w[0]) && number(w[1]) && (number(w[2]) || matches!(w[2], "to" | "through" | "and")))
            // "set of 2 books".
            || (w[0] == "of" && number(w[1]) && books(w[2]))
            // "3 books collection", "5 book set".
            || (number(w[0])
                && matches!(w[1], "books" | "book" | "novels")
                && matches!(w[2], "collection" | "set" | "box" | "bundle" | "series"))
    })
}

/// Whether a name is two books' names with a slash between
/// ("The Passenger / Stella Maris"), or three with dashes
/// ("The Alchemist - The Pilgrimage - By the River Piedra I Sat Down and
/// Wept"). A slash inside a word ("AC/DC", "Fate/Zero") is not, and one
/// dash sets off a subtitle.
fn two_names(name: &str) -> bool {
    let parts = |sign: &str| name.split(sign).filter(|p| !p.trim().is_empty()).count();
    parts(" / ") >= 2 || parts(" - ") >= 3
}

/// Names of books about a book. "Notes on" and "a study of" are not here:
/// *Notes on a Scandal* is a novel and *A Study of History* is Toynbee's.
const COMPANION: [&str; 26] = [
    "approaches to teaching",
    "casebook on",
    "a casebook",
    "critical essays on",
    "critical interpretations",
    "reader s guide to",
    "summary of",
    "summary and",
    "summary analysis",
    "summary review",
    "book summary",
    "study guide",
    "cliffsnotes",
    "cliffs notes",
    "sparknotes",
    "spark notes",
    "teaching guide",
    "teacher s guide",
    "blooms notes",
    "master guides",
    "york notes",
    "monarch notes",
    "key takeaways",
    "conversation starters",
    "lesson plans",
    "literature guide",
];

/// Names of test preparation.
const TEST_PREP: [&str; 14] = [
    "sat prep",
    "act prep",
    "gre prep",
    "gmat",
    "lsat",
    "mcat",
    "test prep",
    "practice test",
    "practice tests",
    "exam prep",
    "exam review",
    "prep plus",
    "prep book",
    "prep course",
];

/// Houses that publish only companions and test preparation, as an author
/// or a publisher. Whole words: "rea" would also be Andrea and Greaves.
const STUDY_HOUSES: [&str; 14] = [
    "kaplan test prep",
    "kaplan publishing",
    "princeton review",
    "peterson s",
    "trivium test prep",
    "cliffs notes",
    "cliffsnotes",
    "sparknotes",
    "spark publishing",
    "supersummary",
    "instaread",
    "bookrags",
    "bright summaries",
    "barron s educational series",
];

/// Subjects a study aid is filed under.
const STUDY_SUBJECTS: [&str; 4] = [
    "study guides",
    "examinations",
    "entrance examinations",
    "outlines syllabi etc",
];

/// Words in a subject that say a work is imaginative literature. A classic
/// is filed under Textbooks and Study guides as well, through its school
/// editions, and these are what tell it from a textbook.
const IMAGINATIVE: [&str; 12] = [
    "fiction",
    "drama",
    "poetry",
    "novel",
    "novels",
    "plays",
    "tragedies",
    "comedies",
    "stories",
    "tales",
    "fables",
    "verse",
];

const PROCEEDINGS: [&str; 5] = [
    "proceedings",
    "symposium",
    "conference on",
    "colloquium",
    "transactions of the",
];

const GOVERNMENT: [&str; 6] = [
    "hearing before",
    "hearings before",
    "report to congress",
    "public law",
    "code of federal regulations",
    "congressional record",
];

/// Who prints a government's documents.
const GOVERNMENT_PRINTERS: [&str; 5] = [
    "government printing office",
    "u s g p o",
    "g p o",
    "h m s o",
    "stationery office",
];

const CATALOG: [&str; 6] = [
    "catalog of",
    "catalogue of",
    "exhibition catalog",
    "exhibition catalogue",
    "auction catalogue",
    "price guide",
];

/// Subjects that are AniList's to list.
const MANGA_SUBJECTS: [&str; 5] = ["manga", "manhwa", "manhua", "light novel", "light novels"];

/// Publishers whose books in English are manga, manhwa and light novels.
/// DC, Marvel, Image, Dark Horse and Fantagraphics are not here: Western
/// graphic novels are books.
const MANGA_HOUSES: [&str; 14] = [
    "viz media",
    "viz",
    "kodansha comics",
    "yen press",
    "yen on",
    "seven seas",
    "seven seas entertainment",
    "tokyopop",
    "shogakukan",
    "shueisha",
    "square enix manga",
    "vertical comics",
    "j novel club",
    "dark horse manga",
];

/// Publishers whose books are comics, which Metron lists under Comics.
/// Pantheon (Maus, Persepolis) and other general houses are not here, nor
/// plain "Image", which is also Doubleday's religious imprint.
const COMIC_HOUSES: [&str; 16] = [
    "dc comics",
    "marvel",
    "marvel comics",
    "marvel worldwide",
    "image comics",
    "dark horse comics",
    "dark horse books",
    "idw publishing",
    "idw",
    "boom studios",
    "boom box",
    "dynamite entertainment",
    "oni press",
    "valiant entertainment",
    "archie comics",
    "vertigo",
];

/// Subjects only a comic carries (`spaced`, so "COMICS & GRAPHIC NOVELS /
/// Superheroes" reads "comics graphic novels superheroes").
const COMIC_SUBJECTS: [&str; 14] = [
    "nyt paperback graphic books",
    "nyt hardcover graphic books",
    "nyt graphic books",
    "comics graphic novels superheroes",
    "superheroes",
    "superhero comic books strips etc",
    "batman fictitious character",
    "superman fictitious character",
    "spider man fictitious character",
    "wonder woman fictitious character",
    "x men fictitious characters",
    "avengers fictitious characters",
    "justice league of america fictitious characters",
    "wolverine fictitious character",
];

/// Print-on-demand imprints anyone can publish through.
const SELF_PUBLISHING: [&str; 12] = [
    "independently published",
    "createspace",
    "lulu com",
    "lulu press",
    "generic",
    "amazon digital services",
    "kindle direct",
    "authorhouse",
    "xlibris",
    "iuniverse",
    "smashwords",
    "notion press",
];

/// Logs at which a self-published book is one people read.
const READ_ENOUGH: i64 = 50;
/// Ratings that say the same with fewer logs.
const RATED_ENOUGH: i64 = 5;
/// Editions past which a self-published title with fewer readers than
/// editions is a print mill's.
const MILL_EDITIONS: i64 = 40;
/// Logs under which a word in the name decides (proceedings, catalogs,
/// periodicals).
const HARDLY_READ: i64 = 50;
/// Editions from which a book nobody has logged is still a published book.
const PUBLISHED_EDITIONS: i64 = 3;

/// Text as the rules compare it: its words, folded, between single spaces
/// and with one at each end, so a phrase is found whole or not at all.
fn spaced(text: &str) -> String {
    format!(" {} ", text::words(text).join(" "))
}

/// Whether any of `texts` holds one of `phrases`, whole.
fn says(texts: &[String], phrases: &[&str]) -> bool {
    texts
        .iter()
        .any(|t| phrases.iter().any(|p| t.contains(&format!(" {p} "))))
}

/// Whether any of `texts` is, or starts with, one of `phrases`.
fn is_or_starts(texts: &[String], phrases: &[&str]) -> bool {
    texts.iter().any(|t| {
        phrases
            .iter()
            .any(|p| t.starts_with(&format!(" {p} ")) || t.trim() == *p)
    })
}

/// "Summary: Sapiens", "SUMMARY - Dune": the word, then a sign, then the
/// book it is about. *Summary Justice* is a novel and has no sign.
fn headed_summary(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    lower
        .strip_prefix("summary")
        .map(str::trim_start)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|sign| matches!(sign, ':' | '-' | '–' | '—' | '&' | '|'))
}

/// How a shop's listing starts its name, where a book starts with its own.
const BOUND_AS: [&str; 9] = [
    "paperback",
    "hardcover",
    "hardback",
    "kindle",
    "kindle edition",
    "ebook",
    "e book",
    "audiobook",
    "audio cd",
];

/// "Paperback - The Silent Patient", "Hardcover: Dune": how it is bound,
/// then a sign, then the book. *Paperback Writer* has no sign.
fn headed_binding(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    BOUND_AS.iter().any(|bound| {
        lower
            .strip_prefix(bound)
            .map(str::trim_start)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|sign| matches!(sign, ':' | '-' | '–' | '—' | '|'))
    })
}

/// Whether one of Open Library's records is listed, and if not, why: what
/// it is (`not_literature`), then what is wrong with the record. Pure.
pub fn judge(book: &Book<'_>) -> Option<Why> {
    not_literature(book).or_else(|| poor_record(book))
}

/// What a book is that no book search lists, whoever keeps it: a study
/// guide, a set, a colouring book, a comic.
pub fn not_literature(book: &Book<'_>) -> Option<Why> {
    let names: Vec<String> = book.names.iter().map(|n| spaced(n)).collect();
    let authors: Vec<String> = book.authors.iter().map(|a| spaced(a)).collect();
    let subjects: Vec<String> = book.subjects.iter().map(|s| spaced(s)).collect();
    let publishers: Vec<String> = book.publishers.iter().map(|p| spaced(p)).collect();
    let formats: Vec<String> = book.formats.iter().map(|f| spaced(f)).collect();

    let imaginative = says(&subjects, &IMAGINATIVE);

    let only_other_forms = says(&formats, &NOT_BOOKS) && !says(&formats, &BOOK_FORMS);
    if only_other_forms || is_or_starts(&subjects, &NOT_BOOK_SUBJECTS) {
        return Some(Why::NotABook);
    }
    if says(&names, &ACTIVITY) {
        return Some(Why::Activity);
    }
    if says(&names, &SETS)
        || is_or_starts(&subjects, &SET_SUBJECTS)
        || names.iter().any(|n| counts_books(n))
        || book.names.iter().any(|n| two_names(n))
    {
        return Some(Why::Set);
    }
    if says(&names, &COMPANION) || book.names.iter().any(|n| headed_summary(n)) {
        return Some(Why::Companion);
    }
    if says(&authors, &STUDY_HOUSES) || says(&publishers, &STUDY_HOUSES) {
        return Some(Why::TestPrep);
    }
    if says(&names, &TEST_PREP) {
        return Some(Why::TestPrep);
    }
    if !imaginative {
        let textbook = subjects
            .iter()
            .any(|s| s.contains(" textbooks ") || s.contains(" textbook "));
        if textbook || is_or_starts(&subjects, &STUDY_SUBJECTS) {
            return Some(Why::Textbook);
        }
    }
    if says(&names, &GOVERNMENT) || says(&publishers, &GOVERNMENT_PRINTERS) {
        return Some(Why::Government);
    }
    if is_or_starts(&subjects, &MANGA_SUBJECTS) || is_or_starts(&publishers, &MANGA_HOUSES) {
        return Some(Why::Manga);
    }
    if is_or_starts(&publishers, &COMIC_HOUSES) || is_or_starts(&subjects, &COMIC_SUBJECTS) {
        return Some(Why::Comic);
    }
    None
}

/// Open Library's own: anyone may add a record there, and its numbers are
/// its readers' logs and its editions.
fn poor_record(book: &Book<'_>) -> Option<Why> {
    let names: Vec<String> = book.names.iter().map(|n| spaced(n)).collect();
    let subjects: Vec<String> = book.subjects.iter().map(|s| spaced(s)).collect();
    let publishers: Vec<String> = book.publishers.iter().map(|p| spaced(p)).collect();
    if book.readers < HARDLY_READ {
        if says(&names, &PROCEEDINGS) || is_or_starts(&subjects, &["congresses"]) {
            return Some(Why::Proceedings);
        }
        if says(&names, &CATALOG) {
            return Some(Why::Catalog);
        }
        if !says(&subjects, &IMAGINATIVE) && is_or_starts(&subjects, &["periodicals", "newspapers"])
        {
            return Some(Why::Periodical);
        }
    }
    // ": Sapiens: A brief history of humankind": a record typed in
    // carelessly, of a book that has a proper one.
    let starts_with_a_sign = |n: &&str| n.trim_start().starts_with([':', ';', ',']);
    if book.names.iter().any(|n| headed_binding(n)) || book.names.iter().any(starts_with_a_sign) {
        return Some(Why::Filler);
    }
    let self_published = says(&publishers, &SELF_PUBLISHING);
    if self_published && book.readers < READ_ENOUGH && book.rated < RATED_ENOUGH {
        return Some(Why::Filler);
    }
    if self_published && book.editions >= MILL_EDITIONS && book.readers < book.editions {
        return Some(Why::Filler);
    }
    if book.readers < 2 && book.rated == 0 && book.editions < PUBLISHED_EDITIONS {
        return Some(Why::Unread);
    }
    None
}

/// Subjects that file a book as made around another work: criticism of it,
/// a guide to it, the book of its film.
const AROUND_SUBJECTS: [&str; 8] = [
    "history and criticism",
    "in literature",
    "criticism and interpretation",
    "study guides",
    "handbooks manuals",
    "film adaptations",
    "film and video adaptations",
    "motion pictures",
];

/// Whether a subject names a work in brackets, by its author or as a film:
/// "Kite runner (Hosseini, Khaled)", "Hunger Games (Motion picture)",
/// "Hunger Games (Series : Collins, Suzanne)". A book filed so is about
/// that work. "Middle Earth (Imaginary place)" names no work.
fn names_a_work(subject: &str) -> bool {
    let Some((_, inside)) = subject.split_once('(') else {
        return false;
    };
    let inside = inside.split(')').next().unwrap_or(inside).to_lowercase();
    inside.contains(',')
        || ["motion picture", "film", "television", "series"]
            .iter()
            .any(|w| inside.contains(w))
}

/// Whether a book's record says it is made around another work (its
/// subjects) or prints it through a self-publishing house. Alone that says
/// little: criticism is literature, and people self-publish novels. Under
/// the name of a book read far more, by somebody else, it says the book is
/// that one's tie-in or a copy of it (`without_namesakes`).
pub fn around(book: &Book<'_>) -> bool {
    let subjects: Vec<String> = book.subjects.iter().map(|s| spaced(s)).collect();
    let publishers: Vec<String> = book.publishers.iter().map(|p| spaced(p)).collect();
    says(&subjects, &AROUND_SUBJECTS)
        || book.subjects.iter().any(|s| names_a_work(s))
        || says(&publishers, &SELF_PUBLISHING)
}

/// Words that say which printing, not which book.
const EDITION_WORDS: [&str; 22] = [
    "edition",
    "deluxe",
    "absolute",
    "anniversary",
    "illustrated",
    "annotated",
    "unabridged",
    "abridged",
    "complete",
    "collector",
    "collectors",
    "special",
    "hardcover",
    "paperback",
    "classics",
    "classic",
    "original",
    "novel",
    "a",
    "an",
    "the",
    "s",
];

/// What two records of one work share: the name without edition words, and
/// the first author's last name. None for a book with no author, which is
/// never merged: an anonymous record says too little to call it the same.
fn work_key(item: &SearchItem) -> Option<(Vec<String>, String)> {
    let author = item.authors.first()?;
    let last = text::words(author).pop()?;
    // Without a closing bracket: "Fourth Wing (Wing and Claw Collection)"
    // is Fourth Wing.
    let bare = match item.name.rfind('(') {
        Some(at) if at > 0 && item.name.trim_end().ends_with(')') => &item.name[..at],
        _ => item.name.as_str(),
    };
    let name: Vec<String> = text::words(bare)
        .into_iter()
        .filter(|w| !EDITION_WORDS.contains(&w.as_str()))
        .collect();
    (!name.is_empty()).then_some((name, last))
}

/// Whether two last names are one author's: the same, or a letter apart in
/// a name long enough to be sure ("Hawkings" beside Paula Hawkins, "Coello"
/// beside Paulo Coelho). Records typed by hand misspell.
fn same_author(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if short.len() < 5 || long.len() - short.len() > 1 {
        return false;
    }
    let front = short
        .iter()
        .zip(long.iter())
        .take_while(|(x, y)| x == y)
        .count();
    let back = short[front..]
        .iter()
        .rev()
        .zip(long[front..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    // What is left between the shared front and back: one letter changed,
    // or one letter more.
    short.len() - front - back <= 1 && long.len() - front - back <= 1
}

/// One card per work: of books with the same name and first author the most
/// read stays, with a cover before without, whatever year each record
/// gives. A book on the bookshelf is never the one taken away.
pub fn one_per_work(items: &mut Vec<SearchItem>) {
    let keys: Vec<Option<(Vec<String>, String)>> = items.iter().map(work_key).collect();
    let same = |a: usize, b: usize| matches!((&keys[a], &keys[b]), (Some(x), Some(y)) if x.0 == y.0 && same_author(&x.1, &y.1));
    let better = |a: &SearchItem, b: &SearchItem| {
        let rank = |i: &SearchItem| {
            (
                i.in_library.is_some(),
                i.poster_path.is_some(),
                i.popularity.unwrap_or(0.0),
            )
        };
        rank(a).partial_cmp(&rank(b)) == Some(std::cmp::Ordering::Greater)
    };
    // Each record's work is the first record it is the same as.
    let count = items.len();
    let mut first: Vec<usize> = (0..count).collect();
    for b in 0..count {
        if let Some(a) = (0..b).find(|a| first[*a] == *a && same(*a, b)) {
            first[b] = a;
        }
    }
    let mut best: Vec<usize> = (0..count).collect();
    for b in 0..count {
        if better(&items[b], &items[best[first[b]]]) {
            best[first[b]] = b;
        }
    }
    // The record that stands for a work takes the place of the first of
    // them, so merging never reorders the list.
    let mut records: Vec<Option<SearchItem>> =
        std::mem::take(items).into_iter().map(Some).collect();
    for at in 0..count {
        let work = first[at];
        if work == at {
            items.extend(records[best[work]].take());
        }
        if records[at].as_ref().is_some_and(|r| r.in_library.is_some()) {
            items.extend(records[at].take());
        }
    }
}

/// Books about a listed book: the name holds that book's whole name and its
/// author's last name, and somebody else wrote it (*Samuel Beckett's Waiting
/// for Godot* by Harold Bloom, beside Beckett's play). Only a list can tell:
/// alone, the name is a name like any other. A book on the bookshelf stays.
fn without_books_about(items: &mut Vec<SearchItem>) {
    let last_name = |i: &SearchItem| i.authors.first().and_then(|a| text::words(a).pop());
    // (the book's name, its author's last name), for books with a name of
    // their own: one word ("It", "Emma") is in too many other names.
    let subjects: Vec<(String, String)> = items
        .iter()
        .filter_map(|i| {
            let name = text::words(&i.name);
            if name.len() < 2 {
                return None;
            }
            Some((spaced(&name.join(" ")), last_name(i)?))
        })
        .collect();
    items.retain(|i| {
        if i.in_library.is_some() {
            return true;
        }
        let name = spaced(&i.name);
        let own = last_name(i);
        !subjects.iter().any(|(about, author)| {
            own.as_deref() != Some(author.as_str())
                && name.len() > about.len()
                && name.contains(about.as_str())
                && name.contains(&format!(" {author} "))
        })
    });
}

/// What a set adds to the name of the book it starts with: *Mistborn
/// Trilogy*, *The Twilight Saga*, *The Hunger Games Trilogy*. "Complete" is
/// not here: *The Complete Sherlock Holmes* is a book people read as one.
const SET_WORDS: [&str; 13] = [
    "trilogy",
    "trilogia",
    "duology",
    "quartet",
    "saga",
    "series",
    "collection",
    "omnibus",
    "set",
    "box",
    "boxed",
    "books",
    "novels",
];

/// Whether what a name has beyond a book's own makes it a set of it: a set
/// word, and nothing else but small words. "The" alone does not: *The Great
/// Gatsby* beside a record filed as *Great Gatsby* is the same novel.
fn says_set(left: &[String]) -> bool {
    let set = |w: &String| SET_WORDS.contains(&w.as_str());
    left.iter().any(set)
        && left
            .iter()
            .all(|w| set(w) || matches!(w.as_str(), "the" | "a" | "of"))
}

/// What a book made around a book adds to its name: the guide to the film,
/// the game, the cookbook. Read as whole phrases in what the name has
/// beyond the book's own.
const AROUND: [&str; 33] = [
    "journal",
    "guidebook",
    "workbook",
    "summary",
    "analysis",
    "notes",
    "sparknotes",
    "study guide",
    "reading guide",
    "screenplay",
    "script",
    "companion",
    "guide",
    "movie",
    "film",
    "making of",
    "official",
    "unofficial",
    "unauthorized",
    "unauthorised",
    "roleplaying",
    "role playing",
    "game",
    "reread",
    "tribute",
    "cookbook",
    "calendar",
    "poster",
    "trivia",
    "quiz",
    "mad libs",
    "world of",
    "art of",
];

/// How a record says which copy it is, beyond `EDITION_WORDS`.
const COPY_WORDS: [&str; 8] = [
    "hardback",
    "kindle",
    "ebook",
    "audiobook",
    "audio",
    "book",
    "by",
    "version",
];

/// Whether what a name has beyond a listed book's own says only which copy
/// it is: how it is bound, which edition, and at most that book's author
/// ("The Silent Patient by Alex Michaelides Paperback").
fn says_copy(left: &[String], author: Option<&String>) -> bool {
    let copy = |w: &String| EDITION_WORDS.contains(&w.as_str()) || COPY_WORDS.contains(&w.as_str());
    let other: Vec<&String> = left.iter().filter(|w| !copy(w)).collect();
    let names_author = author.is_some_and(|a| other.contains(&a));
    !left.is_empty() && (other.is_empty() || (names_author && other.len() <= 3))
}

/// What a publisher adds when it sells one book in pieces.
const PIECE_WORDS: [&str; 12] = [
    "part", "volume", "vol", "one", "two", "three", "four", "1", "2", "3", "4", "of",
];

/// Whether what a name has beyond a listed book's own says it is a piece
/// of it: *The Way of Kings, Part One*.
fn says_piece(left: &[String]) -> bool {
    let piece = |w: &String| PIECE_WORDS.contains(&w.as_str());
    left.iter()
        .any(|w| matches!(w.as_str(), "part" | "volume" | "vol"))
        && left.iter().all(piece)
}

/// A name's words with `inner`'s taken out wherever they stand as a run,
/// or `None` when they do not stand in it. Both are folded words.
fn beyond(name: &[String], inner: &[String]) -> Option<Vec<String>> {
    if inner.is_empty() || name.len() <= inner.len() {
        return None;
    }
    let mut left = Vec::new();
    let mut found = false;
    let mut at = 0;
    while at < name.len() {
        if name[at..].starts_with(inner) {
            found = true;
            at += inner.len();
        } else {
            left.push(name[at].clone());
            at += 1;
        }
    }
    found.then_some(left)
}

/// Sets and books around a book that only a list can show. Alone, *Mistborn
/// Trilogy* is a name like *The New York Trilogy*; beside Sanderson's
/// *Mistborn* it is three books sold as one. Five shapes:
///
/// - a listed book's name, by the same author, with only set words added
///   (*The Twilight Saga* beside *Twilight*);
/// - the names of two listed books by the same author in one name (*Dune
///   Messiah & Children of Dune*);
/// - a listed book's name with what a tie-in adds (*The Lord of the Rings
///   Official Movie Guide*, *Mistborn Adventure Game*), whoever wrote it;
/// - a listed book's name and "Part One" by the same author, or that name
///   first in a row of three, when the book itself is listed;
/// - a listed book's name with only how it is bound, under another
///   author's name, when the book is read `FAR_BETTER_READ` times as much
///   (*Paperback - the Silent Patient* by "Omen King", which 188 logged by
///   mistake beside the novel's 6,180): a copy somebody listed as theirs.
///
/// `names` are the names the list began with, sets included: *A Song of
/// Ice and Fire: Books One to Four* is no book, and still says what *A Song
/// of Ice and Fire Roleplaying* is about. A name of one word is in too many
/// others to say that (*Home*, *The Home Cookbook*), so it counts for a
/// tie-in only when it is read `FAR_BETTER_READ` times as much. A book on
/// the bookshelf stays.
fn without_sets_of_listed(items: &mut Vec<SearchItem>, names: &[Listed]) {
    let last_name = |i: &SearchItem| i.authors.first().and_then(|a| text::words(a).pop());
    items.retain(|i| {
        if i.in_library.is_some() {
            return true;
        }
        let name = text::words(&i.name);
        let own = last_name(i);
        let readers = i.popularity.unwrap_or(0.0);
        let mut held: Vec<&Vec<String>> = Vec::new();
        for (other, author, others_readers) in names {
            // Its own name without the article is no other book.
            if name.get(1..) == Some(&other[..]) {
                continue;
            }
            let Some(left) = beyond(&name, other) else {
                continue;
            };
            let same_author = own.is_some() && own == *author;
            if same_author && says_set(&left) {
                return false;
            }
            let far_better_read = *others_readers >= readers.max(1.0) * FAR_BETTER_READ;
            // A set under another name: "Trilogía Nacidos de la bruma
            // [Mistborn]" beside Mistborn, which ninety times as many read.
            let names_a_set = left.iter().any(|w| SET_WORDS.contains(&w.as_str()));
            if same_author && far_better_read && names_a_set {
                return false;
            }
            if !same_author && far_better_read && says_copy(&left, author.as_ref()) {
                return false;
            }
            // Half of a listed book, sold apart.
            if same_author && far_better_read && says_piece(&left) {
                return false;
            }
            // A listed book's name, a comma, and two more: "Ugly Love,
            // Maybe Someday, and Maybe Not".
            let listed_in_a_row = i.name.split(',').count() >= 3
                && i.name
                    .split(',')
                    .next()
                    .is_some_and(|head| text::words(head) == *other);
            if same_author && other.len() >= 2 && listed_in_a_row {
                return false;
            }
            if other.len() >= 2 || far_better_read {
                let rest = format!(" {} ", left.join(" "));
                if AROUND.iter().any(|p| rest.contains(&format!(" {p} "))) {
                    return false;
                }
            }
            if other.len() >= 2 && same_author {
                held.push(other);
            }
        }
        // Two names of which neither is inside the other: "Dune Messiah"
        // holds "Dune", and is one book.
        let apart = |a: &Vec<String>, b: &Vec<String>| {
            beyond(a, b).is_none() && beyond(b, a).is_none() && a != b
        };
        !held.iter().any(|a| held.iter().any(|b| apart(a, b)))
    });
}

/// Books under a listed book's own name, or that name and more, by
/// somebody else, whose record says they are made around another work or
/// printed by anyone who pays (`around`), when the listed book is read
/// `FAR_BETTER_READ` times as much. The name said nothing: "the lord of the
/// rings" listed two movie guides called *The Lord of the Rings*, "the kite
/// runner" its screenplay and a study guide, "atomic habits" a copy by Phil
/// Graham; their subjects (*Lord of the rings (Tolkien, J.R.R.)*, *Kite
/// runner (Motion picture)*) and their houses did. A book by somebody else
/// whose record says nothing of the kind stays: it is another book of that
/// name. Only a name of two words or more counts for a longer one.
fn without_namesakes(items: &mut Vec<SearchItem>, names: &[Listed]) {
    let last_name = |i: &SearchItem| i.authors.first().and_then(|a| text::words(a).pop());
    items.retain(|i| {
        if i.in_library.is_some() || !i.around {
            return true;
        }
        let name = text::words(&i.name);
        let bare = match name.split_first() {
            Some((first, rest))
                if !rest.is_empty() && matches!(first.as_str(), "the" | "a" | "an") =>
            {
                rest
            }
            _ => &name[..],
        };
        let own = last_name(i);
        let readers = i.popularity.unwrap_or(0.0).max(1.0);
        !names.iter().any(|(other, author, others_readers)| {
            let somebody_else = match (&own, author) {
                (Some(own), Some(author)) => !same_author(own, author),
                _ => true,
            };
            let named = bare == &other[..] || name == *other;
            let holds = other.len() >= 2 && beyond(&name, other).is_some();
            somebody_else && (named || holds) && *others_readers >= readers * FAR_BETTER_READ
        })
    });
}

/// How many times as much a book of one word has to be read before a
/// longer name that holds it is taken to be about it.
const FAR_BETTER_READ: f64 = 20.0;

/// A name a list holds: its folded words, its author's last name, and how
/// many logged the book.
type Listed = (Vec<String>, Option<String>, f64);

/// The names a list holds: whole, before a colon when it has one, and
/// without a leading article when two words or more are left, since a
/// tie-in puts its own word there (*The Unofficial Hunger Games Cookbook*).
/// One word is not enough to go by: *The Help* would answer for every
/// self-help guide.
fn names_listed(items: &[SearchItem]) -> Vec<Listed> {
    let mut names: Vec<Listed> = Vec::new();
    for i in items {
        let author = i.authors.first().and_then(|a| text::words(a).pop());
        let readers = i.popularity.unwrap_or(0.0);
        let whole = text::words(&i.name);
        let mut said = vec![whole.clone()];
        if let Some((head, _)) = i.name.split_once(':') {
            said.push(text::words(head));
        }
        for name in said {
            if name.is_empty() {
                continue;
            }
            let article = matches!(name[0].as_str(), "the" | "a" | "an");
            if article && name.len() >= 3 {
                names.push((name[1..].to_vec(), author.clone(), readers));
            }
            names.push((name, author.clone(), readers));
        }
    }
    names.dedup();
    names
}

/// Times better read that makes one record of a place in a series the book,
/// and the other a translation of it.
const TRANSLATED: f64 = 5.0;

/// Leave out the translations of listed books. Hardcover files *Via da
/// Gormenghast* and *Gli Ancestrali* as books of their own, in the place of
/// the series the English book has (*Titus Alone*, *The Erstwhile*), read by
/// a handful where that one is read by hundreds.
pub fn without_translations(books: &mut Vec<SearchItem>) {
    let place = |b: &SearchItem| {
        let s = b.series.first()?;
        Some((crate::text::words(&s.name), s.place?))
    };
    let read = |b: &SearchItem| b.popularity.unwrap_or(0.0);
    // *Titus Awakes: A Novel* is *Titus Awakes: The Lost Book of Gormenghast*
    // recorded twice: the plain subtitle names nothing of its own.
    let main = |b: &SearchItem| {
        let name = b.name.split(':').next().unwrap_or(&b.name);
        crate::text::words(name)
    };
    let twice = |b: &SearchItem| {
        let plain = b.name.to_lowercase().ends_with(": a novel");
        (plain && !b.authors.is_empty()).then(|| (main(b), b.authors.first().cloned()))
    };
    let named: Vec<_> = books
        .iter()
        .map(|b| ((main(b), b.authors.first().cloned()), read(b)))
        .collect();
    let kept: Vec<_> = books.iter().map(|b| (place(b), read(b))).collect();
    books.retain(|b| {
        b.in_library.is_some()
            || !twice(b).is_some_and(|it| {
                named.iter().any(|(other, readers)| {
                    *other == it && *readers >= read(b).max(1.0) * TRANSLATED
                })
            })
    });
    books.retain(|b| {
        let here = place(b);
        b.in_library.is_some()
            || here.is_none()
            || !kept
                .iter()
                .any(|(at, readers)| *at == here && *readers >= read(b).max(1.0) * TRANSLATED)
    });
}

/// The rules over a list: what `judge` left out goes, unless it is on the
/// bookshelf; an unread book stays when it is exactly the name typed and no
/// listed book has that name; sets of listed books, and books about or
/// around one, go; then one card per work.
pub fn screen(items: &mut Vec<SearchItem>, term: &str) {
    let typed = text::words(term);
    let exact = |i: &SearchItem| text::closeness(&i.name, &typed) == Closeness::Exact;
    let named_and_listed = items.iter().any(|i| i.left_out.is_none() && exact(i));
    let names = names_listed(items);
    // Another record of a comic or a manga is that comic or manga: Open
    // Library keeps some of Batman: Year One's records with no subjects
    // and no publisher, under its name and Frank Miller's.
    let drawn: Vec<(String, Vec<String>)> = items
        .iter()
        .filter(|i| {
            matches!(i.left_out.as_deref(), Some(w) if w == Why::Comic.as_str() || w == Why::Manga.as_str())
        })
        .map(|i| (text::words(&i.name).join(" "), i.authors.clone()))
        .collect();
    let a_drawn_record = |i: &SearchItem| {
        let name = text::words(&i.name).join(" ");
        drawn
            .iter()
            .any(|(n, by)| *n == name && i.authors.iter().any(|a| by.contains(a)))
    };
    items.retain(|i| {
        if i.in_library.is_some() {
            return true;
        }
        if a_drawn_record(i) {
            return false;
        }
        match i.left_out.as_deref() {
            None => true,
            Some(why) => why == Why::Unread.as_str() && !named_and_listed && exact(i),
        }
    });
    without_books_about(items);
    without_sets_of_listed(items, &names);
    without_namesakes(items, &names);
    one_per_work(items);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book<'a>(name: &'a str) -> Book<'a> {
        Book {
            names: vec![name],
            readers: 100,
            rated: 10,
            editions: 3,
            ..Book::default()
        }
    }

    #[test]
    fn a_read_book_with_nothing_against_it_is_listed() {
        assert_eq!(judge(&book("Project Hail Mary")), None);
        // Names that only look like a rule's words.
        for name in [
            "The Notebook",
            "Notes on a Scandal",
            "A Study of History",
            "The Canterbury Tales",
            "Summary Justice",
            "The Map of Salt and Stars",
            // Read as one book, and sold as one: not a set.
            "The Lord of the Rings",
            "The New York Trilogy",
            "The Forsyte Saga",
            "The Complete Sherlock Holmes",
            "A Series of Unfortunate Events",
            "The Book of Sand",
            "Fate/Zero",
            "50 Books to Read Before You Die",
        ] {
            assert_eq!(judge(&book(name)), None, "{name}");
        }
    }

    #[test]
    fn several_books_sold_as_one_are_a_set() {
        for name in [
            "Empyrean Series, 3 Books Collection Set, Fourth Wing, Iron Flame, Onyx Storm, by Rebecca Yarros",
            "Empyrean Serise, Fourth Wing and Iron Flame. Set of 2 Books",
            "The Hunger Games Trilogy Box Set",
            "Harry Potter Boxed Set: Books 1-7",
            "A Court of Thorns and Roses Books 1 to 5",
            "The Complete Series: Percy Jackson",
            "The Passenger / Stella Maris",
            "Six of Crows Duology 2 Books Collection",
        ] {
            assert_eq!(judge(&book(name)), Some(Why::Set), "{name}");
        }
        // Filed as one, whatever it is called.
        let filed = Book {
            subjects: vec!["book_set"],
            ..book("The Empyrean")
        };
        assert_eq!(judge(&filed), Some(Why::Set));
    }

    #[test]
    fn a_published_book_nobody_logged_is_still_a_book() {
        let unlogged = |editions| Book {
            readers: 0,
            rated: 0,
            editions,
            ..book("The Passenger")
        };
        assert_eq!(judge(&unlogged(1)), Some(Why::Unread));
        assert_eq!(judge(&unlogged(14)), None);
    }

    #[test]
    fn each_rule_names_what_it_left_out() {
        let cases: [(&str, Why); 11] = [
            ("Summary of Project Hail Mary by Andy Weir", Why::Companion),
            ("Summary: Sapiens", Why::Companion),
            ("CliffsNotes on Lee's Go Set a Watchman", Why::Companion),
            ("Go Set a Watchman Teaching Guide", Why::Companion),
            ("Heartstopper Colouring Book", Why::Activity),
            ("WorkBook For Project Hail Mary", Why::Activity),
            ("Digital SAT Prep Plus 2024", Why::TestPrep),
            ("Princeton Review GRE Prep, 2025", Why::TestPrep),
            ("Study Guide: The Other Wes Moore", Why::Companion),
            ("Casebook on Waiting for Godot", Why::Companion),
            (
                "Approaches to Teaching Beckett's Waiting for Godot",
                Why::Companion,
            ),
        ];
        for (name, why) in cases {
            assert_eq!(judge(&book(name)), Some(why), "{name}");
        }
    }

    #[test]
    fn a_classic_filed_under_textbooks_is_still_literature() {
        let mut hamlet = book("Hamlet");
        hamlet.subjects = vec!["Drama", "Study guides", "Textbooks", "Examinations"];
        assert_eq!(judge(&hamlet), None);

        let mut calculus = book("Calculus");
        calculus.subjects = vec!["Calculus", "Mathematics textbooks", "Textbooks"];
        assert_eq!(judge(&calculus), Some(Why::Textbook));
    }

    #[test]
    fn a_house_is_matched_by_its_whole_name() {
        let mut prep = book("The Great Gatsby");
        prep.authors = vec!["Cliffs Notes Staff"];
        assert_eq!(judge(&prep), Some(Why::TestPrep));
        // "rea" is in Andrea and Greaves; neither is a study house.
        let mut comic = book("Batman Vol. 3");
        comic.authors = vec!["Chip Zdarsky", "Stefano Andrea"];
        assert_eq!(judge(&comic), None);
    }

    #[test]
    fn manga_and_comics_go_to_their_own_lists() {
        let mut manga = book("Berserk, Vol. 1");
        manga.publishers = vec!["VIZ Media"];
        assert_eq!(judge(&manga), Some(Why::Manga));
        let mut novel = book("Sword Art Online 1");
        novel.subjects = vec!["Light novels", "Fiction"];
        assert_eq!(judge(&novel), Some(Why::Manga));

        let mut batman = book("Batman: Year One");
        batman.publishers = vec!["DC Comics"];
        batman.subjects = vec!["Graphic novels", "Comic books, strips"];
        assert_eq!(judge(&batman), Some(Why::Comic));

        // A novel with a graphic novel among its editions stays a book.
        let mut hobbit = book("The Hobbit");
        hobbit.subjects = vec!["Fiction", "Graphic novels", "Comic books, strips"];
        hobbit.publishers = vec!["Houghton Mifflin", "Del Rey"];
        assert_eq!(judge(&hobbit), None);
    }

    #[test]
    fn self_published_is_filler_only_when_hardly_read() {
        let mut filler = book("Go Set a Watchman");
        filler.publishers = vec!["CreateSpace Independent Publishing Platform"];
        filler.readers = 1;
        filler.rated = 0;
        assert_eq!(judge(&filler), Some(Why::Filler));

        let mut read = book("Wool");
        read.publishers = vec!["Independently Published"];
        read.readers = 900;
        assert_eq!(judge(&read), None);

        // A print mill: hundreds of "editions", fewer readers than editions.
        let mut mill = book("Wild Animals");
        mill.publishers = vec!["Independently Published"];
        mill.readers = 60;
        mill.editions = 479;
        assert_eq!(judge(&mill), Some(Why::Filler));
    }

    #[test]
    fn a_name_that_starts_with_its_binding_is_a_listing() {
        // Open Library's OL30729078W, which 188 people logged by mistake.
        let mut listing = book("Paperback - the Silent Patient");
        listing.publishers = vec!["Independently Published"];
        listing.readers = 188;
        listing.rated = 2;
        assert_eq!(judge(&listing), Some(Why::Filler));
        for name in [
            "Hardcover: Dune",
            "Kindle Edition - Verity",
            "Audiobook | Circe",
        ] {
            assert_eq!(judge(&book(name)), Some(Why::Filler), "{name}");
        }
        for name in ["Paperback Writer", "Hardcover", "The Paperback Apocalypse"] {
            assert_eq!(judge(&book(name)), None, "{name}");
        }
    }

    #[test]
    fn a_film_is_not_a_book() {
        let mut dvd = book("Batman year one");
        dvd.formats = vec!["[videorecording]"];
        assert_eq!(judge(&dvd), Some(Why::NotABook));

        // Open Library's 1984: 731 editions, one of them a CD-ROM.
        let mut novel = book("1984");
        novel.formats = vec!["Paperback", "CD-ROM", "Hardcover", "Audio CD"];
        assert_eq!(judge(&novel), None);
    }

    #[test]
    fn a_record_typed_in_carelessly_goes() {
        assert_eq!(
            judge(&book(": Sapiens: A brief history of humankind")),
            Some(Why::Filler)
        );
        assert_eq!(
            judge(&book(
                "The Alchemist - The Pilgrimage - By the River Piedra I Sat Down and Wept"
            )),
            Some(Why::Set)
        );
        assert_eq!(judge(&book("Spider-Man - Blue")), None);
    }

    #[test]
    fn a_last_name_a_letter_off_is_the_same_author() {
        assert!(same_author("hawkins", "hawkings"));
        assert!(same_author("coelho", "coello"));
        assert!(same_author("rowling", "rowling"));
        assert!(!same_author("king", "ring"));
        assert!(!same_author("hawkins", "dawkinss"));
        let mut items = vec![
            item("The Girl on the Train", "Paula Hawkins", 2014, 860.0),
            item("Girl on the Train", "Paula Hawkings", 2015, 22.0),
        ];
        one_per_work(&mut items);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].authors[0], "Paula Hawkins");
        // Austen and Auster are a letter apart too: it is the same name on
        // the book that makes two records one work.
        let mut items = vec![
            item("Emma", "Jane Austen", 1815, 900.0),
            item("Invisible", "Paul Auster", 2009, 200.0),
        ];
        one_per_work(&mut items);
        assert_eq!(items.len(), 2);
    }

    fn item(name: &str, author: &str, year: i32, readers: f64) -> SearchItem {
        SearchItem {
            kind: "book".into(),
            name: name.into(),
            authors: vec![author.into()],
            year: Some(year),
            popularity: Some(readers),
            poster_path: Some("/openlibrary/1".into()),
            ..SearchItem::default()
        }
    }

    #[test]
    fn records_of_one_work_are_one_card() {
        let mut items = vec![
            item("The Great Gatsby", "F. Scott Fitzgerald", 1925, 177.0),
            item("Tender Is the Night", "F. Scott Fitzgerald", 1934, 300.0),
            item("The Great Gatsby", "F. Scott Fitzgerald", 1920, 3606.0),
            item("Great Gatsby", "Fitzgerald", 2005, 6.0),
            item(
                "The Great Gatsby: Deluxe Edition",
                "F. Scott Fitzgerald",
                2013,
                2.0,
            ),
            // Someone else's book of the same name is another work.
            item("The Great Gatsby", "Stephen Matterson", 1990, 10.0),
        ];
        one_per_work(&mut items);
        let found: Vec<(&str, f64)> = items
            .iter()
            .map(|i| (i.name.as_str(), i.popularity.unwrap_or(0.0)))
            .collect();
        assert_eq!(
            found,
            [
                ("The Great Gatsby", 3606.0),
                ("Tender Is the Night", 300.0),
                ("The Great Gatsby", 10.0)
            ]
        );
    }

    #[test]
    fn a_special_printing_in_brackets_is_the_same_work() {
        let mut items = vec![
            item("Fourth Wing", "Rebecca Yarros", 2023, 3626.0),
            item(
                "Fourth Wing (Wing and Claw Collection)",
                "Rebecca Yarros",
                2025,
                22.0,
            ),
            item("Iron Flame", "Rebecca Yarros", 2023, 2000.0),
        ];
        one_per_work(&mut items);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Fourth Wing", "Iron Flame"]);
    }

    #[test]
    fn a_set_of_listed_books_goes_and_a_trilogy_read_as_one_stays() {
        let names = |items: &[SearchItem]| -> Vec<String> {
            items.iter().map(|i| i.name.clone()).collect()
        };
        let mut items = vec![
            item("Mistborn", "Brandon Sanderson", 2006, 1630.0),
            item("Mistborn Trilogy", "Brandon Sanderson", 2009, 192.0),
            item("Mistborn Adventure Game", "Alex Flagg", 2012, 7.0),
        ];
        screen(&mut items, "mistborn");
        assert_eq!(names(&items), ["Mistborn"]);

        let mut items = vec![
            item("Dune", "Frank Herbert", 1965, 4699.0),
            item("Dune Messiah", "Frank Herbert", 1969, 951.0),
            item("Children of Dune", "Frank Herbert", 1976, 492.0),
            item(
                "Dune, Dune Messiah, Children of Dune",
                "Frank Herbert",
                1979,
                75.0,
            ),
            item(
                "Dune messiah & Children of Dune",
                "Frank Herbert",
                2002,
                24.0,
            ),
        ];
        screen(&mut items, "dune");
        assert_eq!(names(&items), ["Dune", "Dune Messiah", "Children of Dune"]);

        let mut items = vec![
            item("The Lord of the Rings", "J.R.R. Tolkien", 1954, 3005.0),
            item(
                "The Lord of the Rings Official Movie Guide",
                "Brian Sibley",
                2001,
                7.0,
            ),
            item(
                "The Lord of the Rings: The Making of the Movie Trilogy",
                "Brian Sibley",
                2002,
                4.0,
            ),
            // Tolkien's own, and no tie-in.
            item(
                "The Lord of the Rings. Appendices",
                "J.R.R. Tolkien",
                1999,
                12.0,
            ),
        ];
        screen(&mut items, "lord of the rings");
        assert_eq!(
            names(&items),
            ["The Lord of the Rings", "The Lord of the Rings. Appendices"]
        );

        // A copy of a listed book under somebody else's name goes; a book
        // that only shares the name, or is read about as much, stays.
        let mut items = vec![
            item("The Silent Patient", "Alex Michaelides", 2018, 6180.0),
            item("Silent Patient Paperback", "Omen King", 2020, 188.0),
            item(
                "The Silent Patient by Alex Michaelides Hardcover",
                "Book Seller",
                2021,
                60.0,
            ),
            item("Silent Patient", "Darlene Jamison", 2017, 7.0),
            item("The Silent Patient's Wife", "Somebody Else", 2022, 90.0),
        ];
        screen(&mut items, "a silent patient");
        assert_eq!(
            names(&items),
            [
                "The Silent Patient",
                "Silent Patient",
                "The Silent Patient's Wife"
            ]
        );
        let mut items = vec![
            item("The Road", "Cormac McCarthy", 2006, 900.0),
            item("The Road: A Novel", "Jack London", 1907, 300.0),
        ];
        screen(&mut items, "the road");
        assert_eq!(names(&items), ["The Road", "The Road: A Novel"]);

        // A piece of a listed book, a row of books, and a journal sold on
        // a book's name all go; the next book of the series stays.
        let mut items = vec![
            item("The Way of Kings", "Brandon Sanderson", 2010, 1210.0),
            item(
                "The Way of Kings, Part One",
                "Brandon Sanderson",
                2011,
                25.0,
            ),
            item("Words of Radiance", "Brandon Sanderson", 2014, 800.0),
        ];
        screen(&mut items, "the way of kings");
        assert_eq!(names(&items), ["The Way of Kings", "Words of Radiance"]);
        let mut items = vec![
            item("Ugly Love", "Colleen Hoover", 2014, 7189.0),
            item(
                "Ugly Love, Maybe Someday, and Maybe Not",
                "Colleen Hoover",
                2015,
                272.0,
            ),
            item("Atomic Habits", "James Clear", 2016, 67876.0),
            item("Atomic Habits Journal", "Atomic Habit Journal", 2020, 361.0),
            item("Atomic Habits Daily Journal", "Rondyy Roo", 2021, 224.0),
        ];
        screen(&mut items, "love habits");
        assert_eq!(names(&items), ["Ugly Love", "Atomic Habits"]);

        // A name of one word is in many others: a cookbook is not about
        // the novel unless the novel is what everybody reads.
        let mut items = vec![
            item("Home", "Marilynne Robinson", 2008, 40.0),
            item("The Home Cookbook", "Somebody Else", 1990, 30.0),
        ];
        screen(&mut items, "home");
        assert_eq!(names(&items), ["Home", "The Home Cookbook"]);

        // Nothing beside it says these are sets: they are read as one book.
        let mut items = vec![
            item("The New York Trilogy", "Paul Auster", 1987, 900.0),
            item("City of Glass", "Paul Auster", 1985, 300.0),
            item(
                "The Complete Sherlock Holmes",
                "Arthur Conan Doyle",
                1900,
                1066.0,
            ),
            item(
                "Harry Potter and the Chamber of Secrets",
                "J. K. Rowling",
                1998,
                6982.0,
            ),
        ];
        let before = names(&items);
        screen(&mut items, "trilogy");
        assert_eq!(names(&items), before);

        // A tie-in puts its own word where the book has its article.
        let mut items = vec![
            item("The Hunger Games", "Suzanne Collins", 2008, 8719.0),
            item(
                "The Unofficial Hunger Games Cookbook",
                "Emily Ansara Baines",
                2011,
                8.0,
            ),
            item("Hunger Games Trilogy", "Suzanne Collins", 2010, 300.0),
            item("Catching Fire", "Suzanne Collins", 2009, 5000.0),
        ];
        screen(&mut items, "the hunger games");
        assert_eq!(names(&items), ["The Hunger Games", "Catching Fire"]);

        // A set under a translated name still names the book it starts with.
        let mut items = vec![
            item("Mistborn", "Brandon Sanderson", 2006, 1630.0),
            item(
                "Trilogía Nacidos de la bruma [Mistborn]",
                "Brandon Sanderson",
                2021,
                18.0,
            ),
            item("Mistborn: Secret History", "Brandon Sanderson", 2016, 200.0),
        ];
        screen(&mut items, "mistborn");
        assert_eq!(names(&items), ["Mistborn", "Mistborn: Secret History"]);

        // An article is no set word: "The Great Gatsby" beside a record
        // filed as "Great Gatsby" is the novel itself.
        assert!(!says_set(&text::words("the")));
        assert!(says_set(&text::words("the trilogy")));
        assert!(!says_set(&text::words("the trilogy explained")));

        assert_eq!(
            judge(&book("A Song of Ice and Fire: Books One to Four")),
            Some(Why::Set)
        );
    }

    #[test]
    fn a_book_about_a_listed_book_goes() {
        let mut items = vec![
            item("Waiting for Godot", "Samuel Beckett", 1952, 230.0),
            item(
                "Samuel Beckett's Waiting for Godot",
                "Harold Bloom",
                1987,
                6.0,
            ),
            item(
                "Samuel Beckett, Waiting for Godot",
                "Lawrence Graver",
                1989,
                26.0,
            ),
            // The same name by somebody else is another book: it stays.
            item("Waiting for Godot", "Thomas Cousineau", 1989, 8.0),
            // The author's own longer name is his book.
            item(
                "Waiting for Godot: A Tragicomedy by Beckett",
                "Samuel Beckett",
                1954,
                40.0,
            ),
        ];
        screen(&mut items, "waiting for godot");
        let found: Vec<(&str, &str)> = items
            .iter()
            .map(|i| (i.name.as_str(), i.authors[0].as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Waiting for Godot", "Samuel Beckett"),
                ("Waiting for Godot", "Thomas Cousineau"),
                (
                    "Waiting for Godot: A Tragicomedy by Beckett",
                    "Samuel Beckett"
                ),
            ]
        );
        // A one-word name is in too many others to say anything.
        let mut items = vec![
            item("It", "Stephen King", 1986, 9000.0),
            item("Stephen King: How He Wrote It", "A. Critic", 2001, 30.0),
        ];
        screen(&mut items, "it");
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_reissue_with_another_year_is_the_same_work() {
        let mut items = vec![
            item("Sapiens", "Yuval Noah Harari", 2015, 114.0),
            item("Dune", "Frank Herbert", 1965, 9000.0),
            item("Sapiens", "Yuval Noah Harari", 2011, 6226.0),
        ];
        one_per_work(&mut items);
        assert_eq!(items.len(), 2);
        // The most read stands where the first of them stood.
        assert_eq!(items[0].name, "Sapiens");
        assert_eq!(items[0].year, Some(2011));
        assert_eq!(items[1].name, "Dune");
    }

    #[test]
    fn what_is_on_the_bookshelf_is_never_taken_away() {
        let mut kept = item("Summary of Sapiens", "BookNation", 2020, 1.0);
        kept.left_out = Some(Why::Companion.as_str().into());
        kept.in_library = Some("planned".into());
        let mut gone = item("Summary of Sapiens", "FlashBooks", 2017, 18.0);
        gone.left_out = Some(Why::Companion.as_str().into());
        let mut items = vec![
            item("Sapiens", "Yuval Noah Harari", 2011, 6226.0),
            kept,
            gone,
        ];
        screen(&mut items, "sapiens");
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Sapiens", "Summary of Sapiens"]);
    }

    #[test]
    fn an_unread_book_is_found_by_its_name_when_nothing_else_has_it() {
        let unread = |name: &str| {
            let mut i = item(name, "A. Poet", 2019, 0.0);
            i.left_out = Some(Why::Unread.as_str().into());
            i
        };
        // Nothing listed has the name: the small press's book stays.
        let mut items = vec![
            unread("Marsh Songs"),
            item("Marsh", "B. Writer", 2001, 40.0),
        ];
        screen(&mut items, "marsh songs");
        assert_eq!(items.len(), 2);
        // A listed book has the name: the unread record is a second copy.
        let mut items = vec![
            item("Marsh Songs", "C. Author", 2010, 300.0),
            unread("Marsh Songs"),
        ];
        screen(&mut items, "marsh songs");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].popularity, Some(300.0));
    }
}
