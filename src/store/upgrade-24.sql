-- Coppers a player was asked for, until the game says how it ended. The game
-- server counts its bills from the start again when it restarts.
CREATE TABLE bills (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    bill      INTEGER NOT NULL,
    player_id INTEGER NOT NULL REFERENCES players(id),
    coppers   INTEGER NOT NULL,
    at        INTEGER NOT NULL,
    PRIMARY KEY (server_id, bill)
) WITHOUT ROWID;
