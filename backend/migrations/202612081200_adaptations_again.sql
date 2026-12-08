-- Anime now find what they were made from through their first season and
-- the anime lists, so every title is looked up again the next time its page
-- opens. Only the record of when each was last asked goes; the pairs stay.
DELETE FROM adaptation_checked;
