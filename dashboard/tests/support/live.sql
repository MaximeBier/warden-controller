-- Public chat, without commands nor private messages. Kept for `chat_days`.
CREATE TABLE chat (
    id        INTEGER PRIMARY KEY,
    server_id INTEGER NOT NULL REFERENCES servers(id),
    at        INTEGER NOT NULL,
    login     TEXT NOT NULL,
    text      TEXT NOT NULL
);
CREATE INDEX chat_at ON chat(at);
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
    server_id INTEGER NOT NULL REFERENCES servers(id),
    login     TEXT NOT NULL,
    nickname  TEXT NOT NULL,
    joined_at INTEGER NOT NULL,
    spectator INTEGER NOT NULL,
    PRIMARY KEY (server_id, login)
) WITHOUT ROWID;
