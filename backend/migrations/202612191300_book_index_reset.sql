-- Hardcover is where books come from now. The books read ahead from Open
-- Library (22,000 of its records on the live instance), the series Wikidata
-- gave them and the answers Open Library gave a search start again empty:
-- with Hardcover's key they are read only when Hardcover lists nothing or
-- fails, and are no longer read ahead. Nothing anyone keeps is here: the
-- bookshelf, its titles and their covers stay as they are.
DELETE FROM book_index;
DELETE FROM book_index_list;
DELETE FROM book_series;
DELETE FROM book_series_seen;
DELETE FROM tmdb_cache WHERE cache_key LIKE 'openlibrary:search:%';
