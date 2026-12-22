//! Books kept from Open Library before Hardcover was the book source, moved
//! to Hardcover one by one.
//!
//! A book moves only on an ISBN both sites give it, never on its name alone,
//! and it stays the same title: its id, address, readers, ratings and shelves
//! are untouched, and Open Library's id stays linked to it, which is how the
//! films made from it are found. One Hardcover does not have stays as it is
//! and is asked about again after a week.

use crate::catalog::{self, ExternalId};
use crate::error::{AppError, AppResult};
use crate::hardcover::{self, Edition};
use crate::state::AppState;
use crate::text;

/// Books looked up in one pass.
const BATCH: i64 = 5;

/// The Hardcover book a kept book is, of those that carry one of its ISBNs:
/// the one that carries most of them, then the most read. A site's ISBNs hold
/// mistakes, so the names must share a word too; a book known by another name
/// altogether stays where it is. Graphic and light novels are not taken.
fn choose(name: &str, found: &[Edition]) -> Option<i64> {
    const SMALL: [&str; 6] = ["the", "and", "for", "from", "with", "not"];
    let ours = text::words(name);
    let mut books: Vec<(&Edition, usize)> = Vec::new();
    for edition in found.iter().filter(|e| !e.drawn) {
        let theirs = text::words(&edition.name);
        // A word that says something: "the" is shared by half of all books.
        let telling = |w: &String| w.len() > 2 && !SMALL.contains(&w.as_str());
        if !ours.iter().any(|w| telling(w) && theirs.contains(w)) && ours != theirs {
            continue;
        }
        match books.iter_mut().find(|(b, _)| b.book == edition.book) {
            Some((_, carried)) => *carried += 1,
            None => books.push((edition, 1)),
        }
    }
    books
        .into_iter()
        .max_by_key(|(b, carried)| (*carried, b.readers))
        .map(|(b, _)| b.book)
}

/// Look up the next few, and move those Hardcover has. How many were looked
/// at, so the worker knows whether more are waiting.
pub async fn move_due(state: &AppState) -> usize {
    let books = match catalog::open_library_books(&state.pool, BATCH).await {
        Ok(books) => books,
        Err(e) => {
            tracing::warn!(error = %e, "older books not read");
            return 0;
        }
    };
    let mut done = 0;
    for (title_id, name) in books {
        match look_up(state, title_id, &name).await {
            Ok(moved) => {
                if let Some(book) = moved {
                    tracing::info!(title_id, book, "a book is now Hardcover's");
                }
                done += 1;
            }
            // A site that does not answer is asked on the next pass.
            Err(AppError::Books(e)) => {
                tracing::debug!(title_id, error = %e, "older book not looked up");
                break;
            }
            // Anything else is this book's own trouble: it waits its week
            // like the rest, or it stayed first in line and held up the others.
            Err(e) => {
                tracing::warn!(title_id, error = %e, "older book skipped");
                let _ = hardcover::mark_looked_up(state, title_id).await;
                done += 1;
            }
        }
    }
    done
}

async fn look_up(state: &AppState, title_id: i64, name: &str) -> AppResult<Option<i64>> {
    let external = catalog::externals(&state.pool, title_id).await?;
    let mut isbns: Vec<String> = Vec::new();
    for work in &external.openlibrary {
        for isbn in crate::openlibrary::isbns_of_work(state, *work).await? {
            if !isbns.contains(&isbn) {
                isbns.push(isbn);
            }
        }
    }
    let found = hardcover::by_isbns(state, &isbns).await?;
    let moved = match choose(name, &found) {
        Some(book) => {
            match catalog::move_to_hardcover(state, title_id, &ExternalId::Hardcover(book)).await {
                Ok(moved) => moved.then_some(book),
                // An edition of a book Hardcover has since taken away.
                Err(AppError::NotFound(_)) => None,
                Err(e) => return Err(e),
            }
        }
        None => None,
    };
    hardcover::mark_looked_up(state, title_id).await?;
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edition(book: i64, name: &str, readers: i64) -> Edition {
        Edition {
            book,
            name: name.into(),
            readers,
            drawn: false,
        }
    }

    #[test]
    fn the_book_that_carries_most_of_the_isbns_is_the_one() {
        let found = [
            edition(1, "Original Gangstas", 24),
            edition(2, "Original Gangstas: The Untold Story", 2_000),
            edition(1, "Original Gangstas", 24),
        ];
        assert_eq!(choose("Original gangstas", &found), Some(1));
        // As many of each: the one more people read.
        assert_eq!(choose("Original gangstas", &found[..2]), Some(2));
    }

    #[test]
    fn an_isbn_filed_under_another_book_moves_nothing() {
        let found = [edition(9, "Cooking for Two", 900)];
        assert_eq!(choose("The Silent Patient", &found), None);
        assert_eq!(choose("The Silent Patient", &[]), None);
        // Sharing only "the" is sharing nothing.
        let other = [edition(9, "The Cooking Book", 900)];
        assert_eq!(choose("The Silent Patient", &other), None);
    }

    #[test]
    fn a_translation_that_shares_a_word_is_the_book() {
        let found = [edition(3, "Allah Is Not Obliged", 14)];
        assert_eq!(choose("Allah n'est pas obligé", &found), Some(3));
    }

    #[test]
    fn a_graphic_novel_is_not_taken_for_the_book() {
        let drawn = Edition {
            drawn: true,
            ..edition(4, "The Giver", 500)
        };
        assert_eq!(choose("The Giver", &[drawn]), None);
    }
}
