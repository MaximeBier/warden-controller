-- Every visit of a player, for the statistics: who was here, when, how long.
-- It starts empty, as nobody kept this before.
CREATE TABLE visits (
    id        INTEGER PRIMARY KEY,
    server_id INTEGER NOT NULL REFERENCES servers(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    joined_at INTEGER NOT NULL,
    -- Moves on while the player is here.
    left_at   INTEGER NOT NULL,
    driving   INTEGER NOT NULL DEFAULT 0,
    watching  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (server_id, player_id, joined_at)
);
CREATE INDEX visits_by_end ON visits(left_at);

-- What everybody could read in the chat, for the dashboard. Kept for `chat_days`.
CREATE TABLE chat (
    id        INTEGER PRIMARY KEY,
    server_id INTEGER NOT NULL REFERENCES servers(id),
    at        INTEGER NOT NULL,
    login     TEXT NOT NULL,
    -- With its colour codes.
    text      TEXT NOT NULL
);
CREATE INDEX chat_at ON chat(at);
CREATE INDEX chat_by_server ON chat(server_id, at);

-- What is going on now, for the dashboard. When `updated_at` is more than a
-- minute old, Warden is not running. Nobody is in `live_players` unless
-- `connected` is 1: Warden and the game server talk to each other.
CREATE TABLE live_servers (
    server_id   INTEGER PRIMARY KEY REFERENCES servers(id),
    name        TEXT NOT NULL,
    connected   INTEGER NOT NULL,
    map_uid     TEXT NOT NULL,
    map_since   INTEGER NOT NULL,
    max_players INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE TABLE live_players (
    server_id  INTEGER NOT NULL REFERENCES servers(id),
    login      TEXT NOT NULL,
    nickname   TEXT NOT NULL,
    joined_at  INTEGER NOT NULL,
    -- What they drive now is in `live_runs`.
    spectator  INTEGER NOT NULL,
    PRIMARY KEY (server_id, login)
) WITHOUT ROWID;
