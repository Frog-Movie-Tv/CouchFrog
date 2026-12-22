-- Volumes of a manga ticked by hand, where nobody has listed the chapters
-- they hold (`volumes::tick`). Where the chapters are known a volume is read
-- once its last chapter is, and nothing is kept here.
CREATE TABLE volume_read (
    user_id  INTEGER NOT NULL,
    title_id INTEGER NOT NULL,
    -- The printing: 0 for the manga's own volumes (`library_entry.edition`).
    edition  INTEGER NOT NULL DEFAULT 0,
    volume   INTEGER NOT NULL CHECK (volume > 0),
    -- When it was read; NULL when nobody said, which no diary shows.
    read_at  TEXT,
    PRIMARY KEY (user_id, title_id, edition, volume),
    FOREIGN KEY (user_id, title_id) REFERENCES library_entry (user_id, title_id)
        ON DELETE CASCADE
) WITHOUT ROWID;
