-- The track of each week on a server.
CREATE TABLE weekly_tracks (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    -- Its Monday, in days since 1970 on the clock of this machine.
    week      INTEGER NOT NULL,
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    PRIMARY KEY (server_id, week)
) WITHOUT ROWID;

-- The first three of each week that is over.
CREATE TABLE weekly_places (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    week      INTEGER NOT NULL,
    place     INTEGER NOT NULL,
    player_id INTEGER NOT NULL REFERENCES players(id),
    time      INTEGER NOT NULL,
    -- Their prize, if there is one. It is 'sent' on disk before the game server
    -- hears of it, and only a 'due' one is ever sent: never twice.
    coppers   INTEGER,
    state     TEXT CHECK (state IN ('due', 'sent', 'paid', 'failed')),
    PRIMARY KEY (server_id, week, place)
) WITHOUT ROWID;
