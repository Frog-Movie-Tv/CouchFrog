//! The book rules against what Open Library really answered.
//!
//! Each file in `fixtures/books` is one search as Open Library gave it on
//! 2026-12-11, with the fields Frog asks for (ISBN lists cut to two). A
//! search is run the way the route runs it, without a database: the
//! provider's list, the literature rules, then the names that answer. No
//! call is made: the answers are read from disk.

use frog::tmdb::models::SearchItem;

fn recorded(file: &str) -> serde_json::Value {
    let path = format!(
        "{}/tests/fixtures/books/{file}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// What a search for `term` lists from the recorded answer.
fn listed(file: &str, term: &str) -> Vec<SearchItem> {
    let mut found = frog::openlibrary::items(&recorded(file));
    frog::literature::screen(&mut found, term);
    frog::sift::books_named(&mut found, term);
    found
}

fn names(items: &[SearchItem]) -> Vec<String> {
    items
        .iter()
        .map(|i| format!("{} / {}", i.name, i.authors.join(", ")))
        .collect()
}

/// Whether any listed name holds one of these words, whatever its case.
fn any_named(items: &[SearchItem], words: &[&str]) -> Option<String> {
    items
        .iter()
        .map(|i| i.name.clone())
        .find(|n| words.iter().any(|w| n.to_lowercase().contains(w)))
}

#[test]
fn a_named_novel_comes_first_and_its_companions_are_gone() {
    let found = listed("project-hail-mary", "project hail mary");
    assert_eq!(found[0].name, "Project Hail Mary", "{:?}", names(&found));
    assert_eq!(found[0].authors, ["Andy Weir"]);
    // Open Library sent four summaries, a workbook and two study guides.
    assert_eq!(
        any_named(&found, &["summary", "study guide", "workbook"]),
        None,
        "{:?}",
        names(&found)
    );
    // And Othello, King Lear and the rest, which share no word that matters.
    assert!(
        found
            .iter()
            .all(|i| !i.authors.iter().any(|a| a.contains("Shakespeare"))),
        "{:?}",
        names(&found)
    );
}

#[test]
fn a_name_with_a_bracket_finds_the_novel_and_not_nineteen_booklets() {
    // "Go Set a Watchman (" is asked as plain words; the answer is this one.
    let found = listed("go-set-a-watchman", "Go Set a Watchman (");
    assert_eq!(found[0].name, "Go Set A Watchman", "{:?}", names(&found));
    assert_eq!(found[0].authors, ["Harper Lee"]);
    let by_lee = found
        .iter()
        .filter(|i| i.authors.iter().any(|a| a == "Harper Lee"))
        .count();
    assert_eq!(by_lee, 1, "one card per work: {:?}", names(&found));
    assert_eq!(
        any_named(
            &found,
            &[
                "summary",
                "trivia",
                "cliffsnotes",
                "teaching guide",
                "reviewed"
            ]
        ),
        None,
        "{:?}",
        names(&found)
    );
    assert!(found.len() <= 3, "{:?}", names(&found));
}

#[test]
fn a_western_graphic_novel_is_found_by_its_name() {
    let found = listed("batman-year-one", "Batman: Year One");
    assert!(!found.is_empty());
    assert_eq!(found[0].name, "Batman Year One", "{:?}", names(&found));
    assert!(
        found[0].authors.iter().any(|a| a == "Frank Miller"),
        "{:?}",
        names(&found)
    );
    // The film of it is on the list Open Library sent, as a videorecording.
    assert!(
        found
            .iter()
            .all(|i| !i.authors.iter().any(|a| a == "Lauren Montgomery")),
        "{:?}",
        names(&found)
    );
}

#[test]
fn activity_books_and_test_preparation_are_no_literature() {
    let coloring = listed("coloring-book", "coloring book");
    assert_eq!(
        any_named(&coloring, &["coloring", "colouring"]),
        None,
        "{:?}",
        names(&coloring)
    );
    let prep = listed("sat-prep", "sat prep");
    assert!(prep.is_empty(), "{:?}", names(&prep));
}

#[test]
fn a_textbook_filed_as_one_goes_and_a_classic_filed_there_too_stays() {
    // Every calculus book Open Library files under Textbooks is gone. The
    // ones it files under "Calculus" alone stay: nothing says what they are.
    let all = frog::openlibrary::items(&recorded("calculus"));
    let filed: Vec<&str> = all
        .iter()
        .filter(|i| i.left_out.as_deref() == Some("textbook"))
        .map(|i| i.name.as_str())
        .collect();
    assert!(filed.len() >= 10, "{filed:?}");
    assert!(filed.contains(&"Calculus Made Easy"), "{filed:?}");

    // Hamlet is filed under Study guides, through its school editions.
    let found = listed("hamlet", "hamlet");
    assert_eq!(found[0].name, "Hamlet", "{:?}", names(&found));
    assert_eq!(found[0].authors, ["William Shakespeare"]);
    let pride = listed("pride-and-prejudice", "pride and prejudice");
    assert!(
        pride[0].name.to_lowercase().starts_with("pride"),
        "{:?}",
        names(&pride)
    );
    assert_eq!(pride[0].authors, ["Jane Austen"]);
}

#[test]
fn five_records_of_one_novel_are_one_card() {
    let found = listed("the-great-gatsby", "the great gatsby");
    assert_eq!(found[0].name, "The Great Gatsby", "{:?}", names(&found));
    let gatsbys = found
        .iter()
        .filter(|i| {
            i.name.eq_ignore_ascii_case("The Great Gatsby")
                && i.authors
                    .first()
                    .is_some_and(|a| a == "F. Scott Fitzgerald")
        })
        .count();
    assert_eq!(gatsbys, 1, "{:?}", names(&found));
    // CliffsNotes are on the list twice, under two authors.
    assert_eq!(any_named(&found, &["cliffs"]), None, "{:?}", names(&found));
}

#[test]
fn serious_nonfiction_stays_and_its_summaries_go() {
    let found = listed("sapiens", "sapiens");
    assert_eq!(found[0].name, "Sapiens", "{:?}", names(&found));
    assert_eq!(found[0].authors, ["Yuval Noah Harari"]);
    assert_eq!(any_named(&found, &["summary"]), None, "{:?}", names(&found));
    // A novel that only shares the word is a book like any other.
    assert!(
        found
            .iter()
            .any(|i| i.name == "Simon vs. the Homo Sapiens Agenda"),
        "{:?}",
        names(&found)
    );

    let found = listed("to-kill-a-mockingbird", "to kill a mockingbird");
    assert_eq!(
        found[0].name,
        "To Kill a Mockingbird",
        "{:?}",
        names(&found)
    );
    assert_eq!(
        any_named(&found, &["cliffsnotes", "sparknotes", "master guides"]),
        None,
        "{:?}",
        names(&found)
    );
}

/// The count the pull request quotes: how much of what Open Library sent
/// for these twelve searches the rules leave out, by reason.
#[test]
fn what_the_rules_leave_out_of_the_recorded_searches() {
    let mut kept = 0;
    let mut gone: std::collections::BTreeMap<String, usize> = Default::default();
    for file in [
        "batman-year-one",
        "calculus",
        "coloring-book",
        "go-set-a-watchman",
        "hamlet",
        "national-geographic",
        "pride-and-prejudice",
        "project-hail-mary",
        "sapiens",
        "sat-prep",
        "the-great-gatsby",
        "to-kill-a-mockingbird",
    ] {
        for item in frog::openlibrary::items(&recorded(file)) {
            match item.left_out {
                None => kept += 1,
                Some(why) => *gone.entry(why).or_default() += 1,
            }
        }
    }
    println!("kept {kept}, left out {gone:?}");
    let left_out: usize = gone.values().sum();
    // Roughly half of what came back was never a book to read.
    assert!(
        kept > 80 && left_out > 100,
        "kept {kept}, left out {gone:?}"
    );
    for why in [
        "companion",
        "activity",
        "test-prep",
        "textbook",
        "filler",
        "not-a-book",
    ] {
        assert!(gone.contains_key(why), "no {why} in {gone:?}");
    }
}

/// Recorded on 2026-12-12. Open Library files the work as "1984" and its
/// English edition as "Nineteen eighty-four".
#[test]
fn a_book_named_with_a_number_answers_the_number() {
    let found = listed("1984", "1984");
    assert_eq!(found[0].name, "1984", "{:?}", names(&found));
    assert_eq!(found[0].authors, ["George Orwell"]);
    // The study notes on it are not the book.
    assert_eq!(
        any_named(&found, &["sparknotes", "cliffsnotes", "study guide"]),
        None,
        "{:?}",
        names(&found)
    );
}
