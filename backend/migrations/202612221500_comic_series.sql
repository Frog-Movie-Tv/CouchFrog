-- Every comic series Metron lists, read ahead so a search answers from here
-- (`metron::index`). Shared, like the provider caches.
CREATE TABLE comic_series (
    id           INTEGER PRIMARY KEY,
    -- The words of its name, folded, a space at each end: " black hole ".
    words        TEXT NOT NULL,
    -- The same without spaces, for "spiderman".
    squashed     TEXT NOT NULL,
    year         INTEGER,
    issues       INTEGER NOT NULL DEFAULT 0,
    -- Metron's own row of its series list.
    body         TEXT NOT NULL,
    -- Its first issue's cover and number.
    cover        TEXT,
    first_number TEXT,
    -- When its first issue was asked for by itself.
    looked_at    TEXT,
    -- The series this one carries on, issue numbers running through.
    part_of      INTEGER
);
CREATE INDEX idx_comic_series_part_of ON comic_series(part_of) WHERE part_of IS NOT NULL;

-- How far each of Metron's lists has been read.
CREATE TABLE comic_series_list (
    list       TEXT PRIMARY KEY,
    next_page  INTEGER NOT NULL DEFAULT 1,
    started_at TEXT,
    -- What changed after this moment is what the next reading asks for.
    since      TEXT,
    done_at    TEXT
) WITHOUT ROWID;
