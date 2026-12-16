-- The books of a series Open Library does not know as one, from Wikidata
-- (`openlibrary::series`). Open Library names the series of many works
-- itself (`series_name` on its search documents), but not Mistborn's: its
-- second book is found by "mistborn" only through these rows. Shared, like
-- the book index: no row belongs to an account.
--
-- `series` is the Wikidata item (`Q268100`), `work` the Open Library work's
-- number, `names` the series' name as `book_index.names` holds words, so
-- a name typed is matched with LIKE '% word %'.
CREATE TABLE book_series (
    series TEXT NOT NULL,
    work INTEGER NOT NULL,
    name TEXT NOT NULL,
    names TEXT NOT NULL,
    place REAL,
    PRIMARY KEY (series, work)
);

CREATE INDEX book_series_work ON book_series (work);

-- Which works Wikidata has been asked about, and when, so each is asked
-- again only after a while.
CREATE TABLE book_series_seen (
    work INTEGER PRIMARY KEY,
    looked_at TEXT NOT NULL
);
