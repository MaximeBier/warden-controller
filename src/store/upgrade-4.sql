-- The best replay of each map on TMX. `time` is NULL when there is none.
CREATE TABLE tmx_best (
    map_id     INTEGER PRIMARY KEY REFERENCES maps(id),
    time       INTEGER,
    checked_at INTEGER NOT NULL
);
