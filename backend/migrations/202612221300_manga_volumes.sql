-- Which chapters each volume of a manga holds, so a volume is finished when
-- its last chapter is read. Edition 0 is the manga's own volumes, read from
-- Wikipedia's chapter lists (`wikipedia`) and kept only when they add up;
-- another number is a printing's Hardcover series, worked out from the
-- volumes each of its books holds (`volumes`).
CREATE TABLE manga_volume (
    title_id INTEGER NOT NULL REFERENCES title(id) ON DELETE CASCADE,
    edition  INTEGER NOT NULL DEFAULT 0,
    volume   INTEGER NOT NULL,
    first    INTEGER NOT NULL,
    last     INTEGER NOT NULL,
    PRIMARY KEY (title_id, edition, volume)
) WITHOUT ROWID;

-- What a printing is called: "Berserk Deluxe Edition".
CREATE TABLE manga_edition (
    title_id INTEGER NOT NULL REFERENCES title(id) ON DELETE CASCADE,
    edition  INTEGER NOT NULL,
    name     TEXT NOT NULL,
    PRIMARY KEY (title_id, edition)
) WITHOUT ROWID;

-- When a manga's list was last read and when it is read again. The outcome
-- is why nothing is kept, or NULL when the volumes are.
CREATE TABLE manga_volume_check (
    title_id   INTEGER PRIMARY KEY REFERENCES title(id) ON DELETE CASCADE,
    checked_at TEXT NOT NULL,
    next_at    TEXT NOT NULL,
    outcome    TEXT
);

-- The printing someone reads: 0 for the manga's own volumes.
ALTER TABLE library_entry ADD COLUMN edition INTEGER NOT NULL DEFAULT 0;
