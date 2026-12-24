-- AniList's titles are no longer judged by how many follow them: those left
-- out for it are judged again by the worker (quality.rs).
UPDATE title SET quality_tier = NULL, quality_reason = NULL
 WHERE quality_reason = 'obscure on AniList';
