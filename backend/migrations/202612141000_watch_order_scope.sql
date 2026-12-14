-- An override can name where it holds: a universe's key (`wikidata:Q642878`)
-- leaves a title out of that universe and nowhere else. Empty is everywhere,
-- as before.
ALTER TABLE watch_order_override ADD COLUMN scope TEXT;

-- Marvel Television's shows, which Wikidata files in the MCU and the owners
-- do not: out of that universe's order, still in their own.
INSERT INTO watch_order_override (title_ref, action, note, scope, created_at) VALUES
    ('tmdb:tv/1403',  'leave-out', 'Agents of S.H.I.E.L.D.', 'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/61889', 'leave-out', 'Daredevil (Netflix)',    'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/38472', 'leave-out', 'Jessica Jones',          'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/62126', 'leave-out', 'Luke Cage',              'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/62127', 'leave-out', 'Iron Fist',              'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/62285', 'leave-out', 'The Defenders',          'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/67178', 'leave-out', 'The Punisher (Netflix)', 'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/68716', 'leave-out', 'Inhumans',               'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/67466', 'leave-out', 'Runaways',               'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/88987', 'leave-out', 'Helstrom',               'wikidata:Q642878', '2026-12-14T10:00:00Z'),
    ('tmdb:tv/138502','leave-out', 'X-Men ''97',             'wikidata:Q642878', '2026-12-14T10:00:00Z');
