-- A film or show made from a video game, a board game or a toy line read
-- "Based on the book" of a book that only shares the game's name (Arcane and
-- League of Legends). Games and toys are no longer taken as a source. What
-- Wikidata said before is asked again; a pair a member made or took away
-- stays.
DELETE FROM adaptation WHERE origin = 'wikidata' AND removed = 0;
DELETE FROM adaptation_checked;
