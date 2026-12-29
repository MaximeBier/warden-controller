-- Only runs that began after this count for the best times of sections. The
-- older ones are kept.
ALTER TABLE maps ADD COLUMN sections_since INTEGER NOT NULL DEFAULT 0;

-- The best time of a route since then, if somebody drove it.
ALTER TABLE routes ADD COLUMN time_since INTEGER;

-- tmrpg.com refused a request: nothing is read in the background before this.
CREATE TABLE site_rest (
    id    INTEGER PRIMARY KEY CHECK (id = 1),
    until INTEGER NOT NULL
);
