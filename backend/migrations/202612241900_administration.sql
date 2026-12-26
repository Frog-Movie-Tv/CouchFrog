-- What running an open site takes: moderators, a record of what
-- administrators did, an announcement to everyone, and sign-ups refused.

-- A moderator looks after reports and members and nothing else. The role
-- column's CHECK knows three roles, and rebuilding app_user would cascade
-- into every table that points at it, so a moderator is an ordinary account
-- with a mark. `standing` is the one to read: the role with the mark in it.
ALTER TABLE app_user ADD COLUMN moderator INTEGER NOT NULL DEFAULT 0;
ALTER TABLE app_user ADD COLUMN standing TEXT GENERATED ALWAYS AS (
    CASE WHEN role = 'user' AND moderator = 1 THEN 'moderator' ELSE role END
) VIRTUAL;

-- Who did what, and to whom. An account that goes takes its name with it.
CREATE TABLE admin_action (
    id          INTEGER PRIMARY KEY,
    actor_id    INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    target_id   INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    action      TEXT NOT NULL,
    detail      TEXT,
    created_at  TEXT NOT NULL
);
CREATE INDEX admin_action_target ON admin_action (target_id, action);
CREATE INDEX admin_action_actor ON admin_action (actor_id);

-- The line over every page. One at a time; AUTOINCREMENT so a new one never
-- takes the number of one somebody closed.
CREATE TABLE site_notice (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    text        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    ends_at     TEXT
);

-- Email domains and network addresses no new account may come from.
CREATE TABLE sign_up_block (
    id          INTEGER PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('domain', 'address')),
    value       TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    UNIQUE (kind, value)
);
