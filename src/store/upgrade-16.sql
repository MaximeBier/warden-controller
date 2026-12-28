-- The track of each week on a server, and who won it.
CREATE TABLE weekly_tracks (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    -- Its Monday, in days since 1970 on the clock of this machine.
    week      INTEGER NOT NULL,
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    -- Empty until the week is over, or when nobody finished.
    winner_id INTEGER REFERENCES players(id),
    time      INTEGER,
    PRIMARY KEY (server_id, week)
) WITHOUT ROWID;
