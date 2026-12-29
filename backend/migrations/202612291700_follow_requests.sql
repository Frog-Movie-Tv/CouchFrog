-- Asking to follow an account that accepts its followers itself
-- (profile_visibility 'followers'). user_id is who asks. A row goes when it
-- is answered or taken back; accepting it writes the `follow` row.
CREATE TABLE follow_request (
    user_id    INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    follows_id INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    created_at TEXT    NOT NULL,
    PRIMARY KEY (user_id, follows_id),
    CHECK (user_id <> follows_id)
);
CREATE INDEX idx_follow_request_follows ON follow_request (follows_id);
