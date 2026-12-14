-- Shared: a franchise's watch order, worked out once for every title in it
-- (watch_order::build). `body` is the order as JSON: its entries by their
-- providers' ids, their roles and places, and its source material.
CREATE TABLE watch_order (
    id          INTEGER PRIMARY KEY,
    -- What the order is known by: `anilist:16498`, `universe:Q642878`, or
    -- its first title's TMDB key (`movie/245891`).
    slug        TEXT    NOT NULL UNIQUE,
    name        TEXT    NOT NULL,
    body        TEXT    NOT NULL,
    -- The title it was last worked out from, to work it out again.
    seed_title  INTEGER,
    updated_at  TEXT    NOT NULL
);

-- Shared: which order a provider's title is in. `order_id` NULL is a title
-- with no order (standalone, an anthology, a remake); `related` its Related
-- links as JSON, NULL until it has been worked out from this title itself.
CREATE TABLE watch_order_member (
    title_ref   TEXT    PRIMARY KEY,
    order_id    INTEGER REFERENCES watch_order (id) ON DELETE SET NULL,
    related     TEXT,
    checked_at  TEXT    NOT NULL
);

CREATE INDEX idx_watch_order_member_order ON watch_order_member (order_id);

-- Shared: titles a page asked about, for the worker to work out. No foreign
-- key: db::rebuild_title drops and makes `title` again on a new database.
CREATE TABLE watch_order_due (
    title_id    INTEGER PRIMARY KEY,
    asked_at    TEXT    NOT NULL
);

-- Shared: fixes by hand to an order the providers got wrong, applied over
-- whatever they say. `title_ref` as in watch_order_member.
CREATE TABLE watch_order_override (
    id          INTEGER PRIMARY KEY,
    title_ref   TEXT    NOT NULL,
    action      TEXT    NOT NULL
                CHECK (action IN ('leave-out', 'main', 'spin-off', 'special', 'recap', 'story')),
    place       INTEGER,
    note        TEXT,
    created_at  TEXT    NOT NULL
);

CREATE INDEX idx_watch_order_override_ref ON watch_order_override (title_ref);
