-- A title kept private stays out of everything anyone else sees: Activity,
-- the profile, "watched with" and the taste match.
ALTER TABLE library_entry ADD COLUMN private INTEGER NOT NULL DEFAULT 0;

-- Blocking works both ways: neither account sees the other, and neither
-- follows the other any more.
CREATE TABLE block (
    user_id    INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    blocked_id INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    created_at TEXT    NOT NULL,
    PRIMARY KEY (user_id, blocked_id),
    CHECK (user_id <> blocked_id)
);
CREATE INDEX idx_block_blocked ON block (blocked_id);

-- Muting is one way and silent: the muted account's watching leaves the
-- muter's Activity and Home, and nothing else changes.
CREATE TABLE mute (
    user_id    INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    muted_id   INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    created_at TEXT    NOT NULL,
    PRIMARY KEY (user_id, muted_id),
    CHECK (user_id <> muted_id)
);

-- A report about an account, for the administrators. user_id is who sent it.
CREATE TABLE report (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id     INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    reported_id INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    reason      TEXT    NOT NULL,
    note        TEXT,
    created_at  TEXT    NOT NULL,
    handled_at  TEXT
);
CREATE INDEX idx_report_open ON report (handled_at, created_at);
