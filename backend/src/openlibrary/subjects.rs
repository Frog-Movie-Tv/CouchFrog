//! A book's genres from Open Library's subjects.
//!
//! Subjects are free text, written by many hands in many languages: "Love
//! stories", "Fiction, romance, contemporary", "nyt:combined-print…",
//! "Serie:The_Empyrean". Shown as they come they would make a different
//! genre of every spelling. This reads them into one short list, in the same
//! words films and shows use where there is one (Romance, Fantasy, Science
//! Fiction, Mystery…), so the library's genre filter, smart shelves and Stats
//! treat a romance novel and a romance film alike.

/// Each genre and the words in a subject that mean it, most telling first.
/// A subject is matched by whole words, lowercased, so "Romance" finds
/// "Fiction, romance, fantasy" but "Rome" never finds Romance.
const GENRES: &[(&str, &[&str])] = &[
    (
        "Romance",
        &[
            "romance",
            "romances",
            "love stories",
            "romantic",
            "love story",
        ],
    ),
    (
        "Fantasy",
        &[
            "fantasy",
            "fantasies",
            "magic",
            "dragons",
            "fairy tales",
            "wizards",
        ],
    ),
    (
        "Science Fiction",
        &[
            "science fiction",
            "sci-fi",
            "dystopias",
            "dystopian",
            "space opera",
            "time travel",
        ],
    ),
    (
        "Mystery",
        &[
            "mystery",
            "mysteries",
            "detective",
            "detective and mystery stories",
            "whodunit",
        ],
    ),
    ("Thriller", &["thriller", "thrillers", "suspense"]),
    ("Crime", &["crime", "crime fiction", "murder"]),
    (
        "Horror",
        &["horror", "horror stories", "ghost stories", "horror tales"],
    ),
    ("History", &["historical fiction", "historical"]),
    (
        "Adventure",
        &[
            "adventure",
            "adventure stories",
            "adventure and adventurers",
        ],
    ),
    (
        "Comedy",
        &["humor", "humour", "humorous", "humorous stories", "comedy"],
    ),
    ("War", &["war stories", "war fiction"]),
    (
        "Young Adult",
        &[
            "young adult",
            "young adult fiction",
            "ya",
            "teen",
            "teenagers",
        ],
    ),
    (
        "Children's",
        &[
            "juvenile fiction",
            "children's fiction",
            "children's stories",
            "picture books",
        ],
    ),
    (
        "LGBTQ+",
        &[
            "lgbtq", "lgbt", "lgbtq+", "gay", "lesbian", "lesbians", "gay men", "queer",
        ],
    ),
    (
        "Classics",
        &["classics", "classic literature", "classic fiction"],
    ),
    ("Literary Fiction", &["literary fiction", "literary"]),
    ("Poetry", &["poetry", "poems"]),
    ("Comics", &["comics", "graphic novels", "comic books"]),
    (
        "Biography",
        &["biography", "autobiography", "memoir", "memoirs"],
    ),
    ("Self-help", &["self-help", "self help", "personal growth"]),
    ("Non-fiction", &["nonfiction", "non-fiction"]),
];

/// The most genres a book is filed under; past that they stop telling
/// books apart.
const MOST: usize = 4;

/// A subject as lowercased words and phrases: split at commas and `--`,
/// with tag-like subjects (`nyt:…`, `series:…`) left out.
fn phrases(subject: &str) -> Vec<String> {
    if subject.contains(':') || subject.contains('=') {
        return Vec::new();
    }
    subject
        .to_lowercase()
        .split([',', ';', '(', ')'])
        .flat_map(|p| p.split("--"))
        .map(|p| p.trim().trim_end_matches('.').to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Whether `phrase` says `word`: the same phrase, or the word standing
/// whole inside it ("contemporary romance").
fn says(phrase: &str, word: &str) -> bool {
    if phrase == word {
        return true;
    }
    if !word.contains(' ') {
        return phrase
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '+' && c != '\'')
            .any(|w| w == word);
    }
    phrase.contains(word)
}

/// A book's genres, in `GENRES`' order, at most four. A book filed as
/// fiction is not also Non-fiction because one subject says so.
pub fn genres<S: AsRef<str>>(subjects: &[S]) -> Vec<&'static str> {
    let phrases: Vec<String> = subjects.iter().flat_map(|s| phrases(s.as_ref())).collect();
    let mut found: Vec<&'static str> = GENRES
        .iter()
        .filter(|(_, words)| words.iter().any(|w| phrases.iter().any(|p| says(p, w))))
        .map(|(genre, _)| *genre)
        .collect();
    let fiction = phrases
        .iter()
        .any(|p| says(p, "fiction") && !p.contains("non"));
    if fiction && found.len() > 1 {
        found.retain(|g| *g != "Non-fiction" && *g != "Biography" && *g != "Self-help");
    }
    found.truncate(MOST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_romantasy_is_romance_then_fantasy() {
        assert_eq!(
            genres(&[
                "Fantasía",
                "Fantasy",
                "Fiction",
                "Romance",
                "nyt:combined-print-and-e-book-fiction=2023-05-21",
                "Serie:The_Empyrean",
            ]),
            vec!["Romance", "Fantasy"]
        );
    }

    #[test]
    fn subjects_are_read_by_their_parts() {
        assert_eq!(
            genres(&["Fiction, romance, contemporary", "Love stories"]),
            vec!["Romance"]
        );
        assert_eq!(
            genres(&[
                "Detective and mystery stories",
                "Fiction, thrillers, suspense"
            ]),
            vec!["Mystery", "Thriller"]
        );
        assert_eq!(
            genres(&["Dystopias", "Young adult fiction"]),
            vec!["Science Fiction", "Young Adult"]
        );
    }

    #[test]
    fn a_word_inside_another_word_says_nothing() {
        assert!(genres(&["Rome (Italy)", "Romanesque architecture"]).is_empty());
        assert!(genres(&["Magical realism"]).is_empty());
    }

    #[test]
    fn fiction_is_never_also_non_fiction() {
        assert_eq!(
            genres(&["Fiction, historical", "Biography", "Historical fiction"]),
            vec!["History"]
        );
        assert_eq!(
            genres(&["Biography", "Nonfiction"]),
            vec!["Biography", "Non-fiction"]
        );
    }

    #[test]
    fn at_most_four() {
        let many = genres(&["Romance", "Fantasy", "Horror", "Mystery", "Humor", "Poetry"]);
        assert_eq!(many.len(), 4);
        assert_eq!(many[0], "Romance");
    }
}
