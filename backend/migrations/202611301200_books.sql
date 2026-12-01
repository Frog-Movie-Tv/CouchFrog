-- Books. A book is a title of kind 'book' from Open Library (its work), read
-- by the chapter like a manga. `db::rebuild_title` lets `title.kind` hold it,
-- which a CHECK constraint only allows by rebuilding the table.

-- How long a book is, from its English edition. Shown, never counted: a
-- book is followed by its chapters, which stand in `episode_count`.
ALTER TABLE title ADD COLUMN pages INTEGER;

-- Open Library's works and ISBNs as providers. Nothing references
-- `title_external`, so it is rebuilt here to widen its CHECK. An ISBN, like
-- an IMDb id, only ever points at a title another provider describes.
CREATE TABLE title_external_new (
    title_id    INTEGER NOT NULL REFERENCES title (id) ON DELETE CASCADE,
    provider    TEXT    NOT NULL
                CHECK (provider IN ('tmdb', 'anilist', 'imdb', 'openlibrary', 'isbn')),
    external_id TEXT    NOT NULL,
    is_primary  INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1)),
    gone_at     TEXT,
    added_at    TEXT    NOT NULL,
    PRIMARY KEY (provider, external_id),
    CHECK (provider NOT IN ('imdb', 'isbn') OR is_primary = 0)
);

INSERT INTO title_external_new (title_id, provider, external_id, is_primary, gone_at, added_at)
SELECT title_id, provider, external_id, is_primary, gone_at, added_at FROM title_external;

DROP TABLE title_external;
ALTER TABLE title_external_new RENAME TO title_external;

CREATE INDEX idx_title_external_title ON title_external (title_id);
CREATE UNIQUE INDEX idx_title_external_primary ON title_external (title_id) WHERE is_primary = 1;

-- Shared: a book or manga and the film or show made from it, by the
-- providers' own ids, so either side can be shown before anyone on this Frog
-- has opened it. `origin` says who knew: Wikidata, AniList, or a member who
-- linked the two by hand. A link a member took away stays, `removed`, so the
-- next look at Wikidata or AniList does not bring it back.
CREATE TABLE adaptation (
    source_provider TEXT    NOT NULL CHECK (source_provider IN ('openlibrary', 'anilist')),
    source_id       TEXT    NOT NULL,
    screen_provider TEXT    NOT NULL CHECK (screen_provider IN ('tmdb', 'anilist')),
    screen_id       TEXT    NOT NULL,
    origin          TEXT    NOT NULL CHECK (origin IN ('wikidata', 'anilist', 'member')),
    removed         INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
    added_at        TEXT    NOT NULL,
    PRIMARY KEY (source_provider, source_id, screen_provider, screen_id)
);

CREATE INDEX idx_adaptation_screen ON adaptation (screen_provider, screen_id);

-- Shared: when a title's adaptations were last looked up, by provider id, so
-- a page asks Wikidata or AniList about the same title once a month at most.
CREATE TABLE adaptation_checked (
    provider    TEXT NOT NULL,
    external_id TEXT NOT NULL,
    checked_at  TEXT NOT NULL,
    PRIMARY KEY (provider, external_id)
);
