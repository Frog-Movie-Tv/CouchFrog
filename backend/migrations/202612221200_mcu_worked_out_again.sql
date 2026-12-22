-- 202612221000 asked for the MCU's order by a slug it does not have, so
-- nothing was worked out again: a universe is kept as
-- `universe:wikidata:Q642878`.
INSERT OR IGNORE INTO watch_order_due (title_id, asked_at)
SELECT seed_title, '2026-12-22T12:00:00Z' FROM watch_order
 WHERE slug = 'universe:wikidata:Q642878' AND seed_title IS NOT NULL;
