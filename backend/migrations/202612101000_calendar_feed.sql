-- A private calendar feed per account: what it follows, as iCalendar, at an
-- address only its owner knows. The code is kept as a hash, like every
-- other link code, so the database never holds a working address.
CREATE TABLE calendar_feed (
    user_id INTEGER PRIMARY KEY REFERENCES app_user(id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_read_at TEXT
);
