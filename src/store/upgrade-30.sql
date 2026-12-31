-- How often everybody came to a server before Warden, from the controller that
-- counted then. Only the numbers are known: `visits` has the visits since.
CREATE TABLE visits_before (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    visits    INTEGER NOT NULL,
    PRIMARY KEY (server_id, player_id)
) WITHOUT ROWID;
