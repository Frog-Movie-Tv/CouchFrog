-- Events make themselves from what TMDB lists in cinemas and coming to
-- them (`events::auto`). An administrator only takes one away, which marks
-- it removed so it is not made again while the film still shows.
--
-- popularity: TMDB's, as last listed; the most anticipated leads Home.
-- auto: made by the worker, not by hand.
-- in_cinemas_at: the last time TMDB listed the film as now playing here;
-- a film's event lasts while it is in cinemas.
ALTER TABLE event ADD COLUMN popularity REAL;
ALTER TABLE event ADD COLUMN auto INTEGER NOT NULL DEFAULT 0;
ALTER TABLE event ADD COLUMN in_cinemas_at TEXT;
-- removed: taken away by an administrator, kept off everything.
ALTER TABLE event ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;

-- When TMDB's lists were last read for events, once every few hours.
CREATE TABLE event_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    listed_at TEXT
);
INSERT INTO event_state (id) VALUES (1);
