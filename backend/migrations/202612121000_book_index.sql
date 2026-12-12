-- Books Frog has seen at Open Library, kept so a search by name answers from
-- here at once while Open Library, which takes one to six seconds, is asked
-- behind it. Shared, like the provider caches: no row belongs to an account.
--
-- `names` is every word a book is found by (its name, its English edition's
-- name, its authors), folded, between single spaces with one at each end, so
-- a whole word is matched with LIKE '% word %'. `doc` is Open Library's
-- search document for the work, packed like the provider cache's bodies.
CREATE TABLE book_index (
    work INTEGER PRIMARY KEY,
    names TEXT NOT NULL,
    readers INTEGER NOT NULL DEFAULT 0,
    doc BLOB NOT NULL,
    seen_at TEXT NOT NULL
);

-- A search reads names and readers only, so it never touches the documents
-- of the books that do not answer.
CREATE INDEX book_index_names ON book_index (names, readers);

-- How far each list of well-read books has been read into the index
-- (`openlibrary::index`): the page reached, and when the list was last
-- read to its end.
CREATE TABLE book_index_list (
    list TEXT PRIMARY KEY,
    page INTEGER NOT NULL DEFAULT 0,
    finished_at TEXT
);
