-- The replays TMX lists for a map, to show them again without asking.
CREATE TABLE tmx_replays (
    map_id INTEGER NOT NULL REFERENCES maps(id),
    id     INTEGER NOT NULL,
    time   INTEGER NOT NULL,
    driver TEXT NOT NULL,
    PRIMARY KEY (map_id, id)
) WITHOUT ROWID;
-- Every map is asked for again when it is played, to fill it.
UPDATE tmx_best SET checked_at = 0;
