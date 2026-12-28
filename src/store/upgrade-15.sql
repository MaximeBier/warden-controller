-- The tracks of each server, for the dashboard.
CREATE TABLE server_maps (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    uid       TEXT NOT NULL,
    PRIMARY KEY (server_id, uid)
) WITHOUT ROWID;
