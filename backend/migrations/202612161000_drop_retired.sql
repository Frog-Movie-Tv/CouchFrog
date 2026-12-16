-- Tables and columns nothing has read or written since 2.0. 2.2.0, the
-- release a failed update rolls back to, never touches them either, so this
-- needs no new schema generation.

-- Invite links, replaced by open sign-up (202612091800_open_sign_up).
DROP TABLE IF EXISTS invite;

-- The watch-first list events once had (decided against on 2026-12-10).
DROP TABLE IF EXISTS event_title;

-- Episodes are not rated: ratings are the title's or a season's
-- (202610291700_anilist_overhaul carried over every season whose
-- episodes agreed).
ALTER TABLE episode_state DROP COLUMN rating;

-- How many shows the Airing list held, written by nothing since it was made.
ALTER TABLE airing_state DROP COLUMN shows;
