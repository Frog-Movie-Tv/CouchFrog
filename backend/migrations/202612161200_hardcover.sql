-- Hardcover as a book provider. With a key, a book is looked for there first
-- and Open Library only when Hardcover finds nothing, so a book opened from
-- Hardcover is primary there (`hardcover`, its book id). Books already kept
-- stay Open Library's. Nothing references `title_external`, so it is rebuilt
-- here to widen its CHECK, as the books migration did.
CREATE TABLE title_external_new (
    title_id    INTEGER NOT NULL REFERENCES title (id) ON DELETE CASCADE,
    provider    TEXT    NOT NULL
                CHECK (provider IN ('tmdb', 'anilist', 'imdb', 'openlibrary', 'isbn', 'hardcover')),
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
