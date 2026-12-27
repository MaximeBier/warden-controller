-- What the admins chose in the game, for each server.
CREATE TABLE settings (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    name      TEXT NOT NULL,
    value     TEXT NOT NULL,
    PRIMARY KEY (server_id, name)
) WITHOUT ROWID;
