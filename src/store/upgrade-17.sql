-- Coppers that players gave to a server.
CREATE TABLE donations (
    id        INTEGER PRIMARY KEY,
    server_id INTEGER NOT NULL REFERENCES servers(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    coppers   INTEGER NOT NULL,
    at        INTEGER NOT NULL
);
