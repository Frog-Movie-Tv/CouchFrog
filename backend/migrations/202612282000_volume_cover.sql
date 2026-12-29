-- The cover of each volume of a manga or a comic, by printing (0 for its own
-- volumes), so a reader's library shows the volume they are on without
-- asking anyone. Shared: which volume that is, is worked out for each
-- account as its lists are read (`volumes::covers`).
CREATE TABLE volume_cover (
    title_id INTEGER NOT NULL REFERENCES title(id) ON DELETE CASCADE,
    edition  INTEGER NOT NULL DEFAULT 0,
    volume   INTEGER NOT NULL,
    cover    TEXT NOT NULL,
    PRIMARY KEY (title_id, edition, volume)
) WITHOUT ROWID;

-- When a title's volumes are looked up again without anyone opening it.
CREATE TABLE volume_cover_check (
    title_id INTEGER PRIMARY KEY REFERENCES title(id) ON DELETE CASCADE,
    next_at  TEXT NOT NULL
);
