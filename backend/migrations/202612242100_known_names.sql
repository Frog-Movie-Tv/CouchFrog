-- The names of the best known films, shows, anime and manga, read ahead so a
-- misspelt search can be put right (`spelling`). Shared, like the provider
-- caches.
CREATE TABLE known_name (
    -- movie, tv, anime or manga.
    source TEXT NOT NULL,
    -- The provider's id: TMDB's for a film or show, AniList's for the rest.
    ref    INTEGER NOT NULL,
    name   TEXT NOT NULL,
    -- How known it is, in thousandths of what counts as known at its source.
    fame   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (source, ref, name)
) WITHOUT ROWID;

-- How far each list has been read.
CREATE TABLE known_name_list (
    source    TEXT PRIMARY KEY,
    next_page INTEGER NOT NULL DEFAULT 1,
    done_at   TEXT
) WITHOUT ROWID;
