-- In which order the routes of a map were found: they keep their number. Those
-- known already get the one of their best time. `time_since` is no longer used.
ALTER TABLE routes ADD COLUMN number INTEGER NOT NULL DEFAULT 0;

UPDATE routes SET number = (
    SELECT count(*) FROM routes o
    WHERE o.map_id = routes.map_id AND (o.time, o.gates) <= (routes.time, routes.gates)
);
