-- Whether a title is worth listing (quality.rs): listable, hidden or
-- blocked, worked out when the title is written. NULL until then; the
-- worker fills older rows.
ALTER TABLE title ADD COLUMN quality_tier TEXT;
ALTER TABLE title ADD COLUMN quality_reason TEXT;

-- An administrator's word on one title, over the rules. No foreign key, as
-- with status_change: db::rebuild_title drops and makes `title` again.
CREATE TABLE quality_override (
    title_id INTEGER PRIMARY KEY,
    tier     TEXT    NOT NULL CHECK (tier IN ('listable', 'hidden', 'blocked')),
    set_by   INTEGER,
    set_at   TEXT    NOT NULL
);

-- Airing keeps every show and film TMDB lists this week; the page shows
-- the listable ones, and the rest only to whoever has them in the library.
ALTER TABLE airing_show ADD COLUMN listable INTEGER NOT NULL DEFAULT 1;
ALTER TABLE airing_film ADD COLUMN listable INTEGER NOT NULL DEFAULT 1;
