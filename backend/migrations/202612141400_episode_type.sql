-- TMDB's word for an episode that ends a season ('finale') or breaks it
-- ('mid_season'), so the title page, the Calendar and Airing can say so. A
-- premiere needs no column: it is a season's first episode.
ALTER TABLE episode ADD COLUMN episode_type TEXT;
ALTER TABLE airing_episode ADD COLUMN episode_type TEXT;
