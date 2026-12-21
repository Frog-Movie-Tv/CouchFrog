-- Star Wars titles Wikidata files in the universe's story that stand
-- outside it: Visions is an anthology of other studios' tellings, and the
-- two Ewok TV films are not part of the films' story. They stay in the
-- order as spin-offs, unnumbered.
INSERT INTO watch_order_override (title_ref, action, note, scope, created_at) VALUES
    ('tmdb:tv/114478',   'spin-off', 'Anthology',  NULL, '2026-12-21T13:00:00Z'),
    ('tmdb:tv/289324',   'spin-off', 'Anthology',  NULL, '2026-12-21T13:00:00Z'),
    ('tmdb:movie/1884',  'spin-off', 'TV film',    NULL, '2026-12-21T13:00:00Z'),
    ('tmdb:movie/10372', 'spin-off', 'TV film',    NULL, '2026-12-21T13:00:00Z');
