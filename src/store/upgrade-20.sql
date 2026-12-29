-- The checkpoints of the track around a section time, once the way of the car
-- was read. 0 is the start line, 65535 the finish line.
CREATE TABLE section_places (
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    section   INTEGER NOT NULL,
    time      INTEGER NOT NULL,
    from_gate INTEGER NOT NULL,
    to_gate   INTEGER NOT NULL,
    PRIMARY KEY (map_id, player_id, section, time)
) WITHOUT ROWID;

-- The orders in which finished runs took the checkpoints, two bytes for each,
-- with the best time of each.
CREATE TABLE routes (
    map_id INTEGER NOT NULL REFERENCES maps(id),
    gates  BLOB NOT NULL,
    time   INTEGER NOT NULL,
    PRIMARY KEY (map_id, gates)
) WITHOUT ROWID;
