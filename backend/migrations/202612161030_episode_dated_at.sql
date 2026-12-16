-- When Frog learned an episode's day: as it was first listed, and again
-- whenever its provider moved it. An episode TMDB lists or dates only after
-- it aired is still announced (crate::announce), which a window on the day
-- alone missed. Rows from before stay NULL, which reads as long known.
ALTER TABLE episode ADD COLUMN dated_at TEXT;
