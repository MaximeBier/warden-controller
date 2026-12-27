-- Runs that did not reach the finish line, for the best time of each section.
-- They stay as they were driven: what counts is chosen when they are read.
CREATE TABLE attempts (
    id          INTEGER PRIMARY KEY,
    map_id      INTEGER NOT NULL REFERENCES maps(id),
    player_id   INTEGER NOT NULL REFERENCES players(id),
    server_id   INTEGER REFERENCES servers(id),
    ended_at    INTEGER NOT NULL,
    -- Cumulative times, as in `runs`.
    checkpoints BLOB NOT NULL
);
CREATE INDEX attempts_by_player ON attempts(map_id, player_id);
