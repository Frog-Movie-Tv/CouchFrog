-- Events are made by an administrator from any title, no longer from packs
-- compiled into a release. What a pack said now sits on the event itself.
ALTER TABLE event ADD COLUMN name TEXT;
ALTER TABLE event ADD COLUMN season INTEGER;
ALTER TABLE event ADD COLUMN opens TEXT;
ALTER TABLE event ADD COLUMN accent TEXT;
-- TMDB's title ("movie/1003596") for an event set up before its title was
-- Frog's; the worker makes it Frog's and fills title_id.
ALTER TABLE event ADD COLUMN tmdb_ref TEXT;

-- Doomsday, the one event there was, carries over as any other.
INSERT OR IGNORE INTO event (slug, release_day, created_at, updated_at)
VALUES ('avengers-doomsday', '2026-12-16', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
        strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));
UPDATE event
   SET name = 'Doomsday', opens = 'cinemas', accent = '#5dff9b',
       tmdb_ref = 'movie/1003596'
 WHERE slug = 'avengers-doomsday';

-- Events no longer have a list to be ready for. Nobody could hold Ready yet:
-- it was given at zero, and Doomsday's is still to come.
DELETE FROM badge
 WHERE rule LIKE 'event.%.ready'
   AND NOT EXISTS (SELECT 1 FROM badge_award a WHERE a.badge_id = badge.id);
