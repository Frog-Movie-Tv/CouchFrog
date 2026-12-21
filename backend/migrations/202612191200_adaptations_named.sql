-- Wikidata lists Open Library's record of Dune Messiah among those of the
-- novel Dune, so Dune (2021) read "Based on Dune Messiah" and Dune Messiah
-- listed every Dune film. A work with several records must now bear the
-- book's own name. What Wikidata said before is asked again; a pair a
-- member made or took away stays.
DELETE FROM adaptation WHERE origin = 'wikidata' AND removed = 0;
DELETE FROM adaptation_checked;
