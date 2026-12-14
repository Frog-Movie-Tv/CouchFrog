-- Every title's sources and watch order are worked out again: Wikidata's
-- merged Open Library copies are now followed, its book series found by
-- their first volume and comics left out (Dune, Game of Thrones and others
-- had no book, Avengers: Endgame an unrelated one), and adverts leave the
-- anime orders.
DELETE FROM adaptation_checked;
UPDATE watch_order_member SET checked_at = '2000-01-01T00:00:00Z';
