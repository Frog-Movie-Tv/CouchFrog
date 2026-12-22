-- Cloak & Dagger is Marvel Television's, like the shows already left out of
-- the MCU's order; no film or series of the MCU refers to it. Agent Carter
-- stays: her show is the films' own story, and its Jarvis is in Endgame.
INSERT INTO watch_order_override (title_ref, action, note, scope, created_at) VALUES
    ('tmdb:tv/66190', 'leave-out', 'Cloak & Dagger', 'wikidata:Q642878', '2026-12-22T10:00:00Z');

-- The MCU's order is worked out again with it.
INSERT OR IGNORE INTO watch_order_due (title_id, asked_at)
SELECT seed_title, '2026-12-22T10:00:00Z' FROM watch_order
 WHERE slug = 'universe:Q642878' AND seed_title IS NOT NULL;
