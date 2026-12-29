-- The order of the checkpoints in the best run of a map, 2 bytes each. Empty
-- when its replay did not tell.
CREATE TABLE record_routes (
    map_id  INTEGER PRIMARY KEY REFERENCES maps(id),
    time    INTEGER NOT NULL,
    gates   BLOB NOT NULL,
    read_at INTEGER NOT NULL
);
