-- A light novel is AniList's, of kind manga (its place is a count of
-- chapters and its sync a manga's), and is listed with books. Those kept
-- already are known by the reason lists left them out.
ALTER TABLE title ADD COLUMN light_novel INTEGER NOT NULL DEFAULT 0;
UPDATE title SET light_novel = 1
 WHERE kind = 'manga' AND quality_reason = 'music video or light novel';
