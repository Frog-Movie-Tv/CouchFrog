-- Anyone can sign up. An account has an email, confirmed by a link, and
-- follows the people whose watching it sees.

ALTER TABLE app_user ADD COLUMN email TEXT;
ALTER TABLE app_user ADD COLUMN email_verified_at TEXT;

-- Accounts from before sign-up opened came by invitation, which vouched for
-- them as a confirmed email does now.
UPDATE app_user SET email_verified_at = created_at;

-- One account per address, however it is capitalised.
CREATE UNIQUE INDEX idx_app_user_email ON app_user (lower(email)) WHERE email IS NOT NULL;

-- A confirmation link: only the SHA-256 of its code, as with sessions and
-- reset links. One per account; a new one replaces it.
CREATE TABLE email_verification (
    code_hash  TEXT PRIMARY KEY,
    user_id    INTEGER NOT NULL UNIQUE REFERENCES app_user (id) ON DELETE CASCADE,
    email      TEXT    NOT NULL,
    created_at TEXT    NOT NULL,
    expires_at TEXT    NOT NULL
);

-- Who follows whom: `user_id` sees `follows_id`'s watching.
CREATE TABLE follow (
    user_id    INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    follows_id INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    created_at TEXT    NOT NULL,
    PRIMARY KEY (user_id, follows_id),
    CHECK (user_id <> follows_id)
);

CREATE INDEX idx_follow_follows ON follow (follows_id);

-- Everyone here before sign-up opened saw everyone else; they keep doing so.
INSERT INTO follow (user_id, follows_id, created_at)
SELECT a.id, b.id, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
  FROM app_user a
  JOIN app_user b ON a.id <> b.id;
