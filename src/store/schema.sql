-- Times are in milliseconds, dates are Unix seconds (UTC).
-- Checkpoints are packed as little-endian u32 cumulative times.

CREATE TABLE servers (
    id   INTEGER PRIMARY KEY,
    key  TEXT NOT NULL UNIQUE
);

CREATE TABLE players (
    id         INTEGER PRIMARY KEY,
    login      TEXT NOT NULL UNIQUE,
    nickname   TEXT NOT NULL DEFAULT '',
    zone       TEXT NOT NULL DEFAULT '',
    first_seen INTEGER NOT NULL DEFAULT 0,
    last_seen  INTEGER NOT NULL DEFAULT 0,
    -- Play time counted before Warden, in seconds.
    past_time  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE maps (
    id          INTEGER PRIMARY KEY,
    uid         TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL DEFAULT '',
    author      TEXT NOT NULL DEFAULT '',
    environment TEXT NOT NULL DEFAULT '',
    author_time INTEGER,
    checkpoints INTEGER,
    tmx_id      INTEGER
);

-- Every finished run. `server_id` is NULL for imported ones.
CREATE TABLE runs (
    id          INTEGER PRIMARY KEY,
    map_id      INTEGER NOT NULL REFERENCES maps(id),
    player_id   INTEGER NOT NULL REFERENCES players(id),
    server_id   INTEGER REFERENCES servers(id),
    time        INTEGER NOT NULL,
    finished_at INTEGER NOT NULL,
    checkpoints BLOB NOT NULL
);
CREATE INDEX runs_by_player ON runs(map_id, player_id, time);

-- The best run of each player on each map.
CREATE TABLE records (
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    run_id    INTEGER NOT NULL REFERENCES runs(id),
    time      INTEGER NOT NULL,
    set_at    INTEGER NOT NULL,
    PRIMARY KEY (map_id, player_id)
) WITHOUT ROWID;
CREATE INDEX records_by_time ON records(map_id, time, set_at);
CREATE INDEX records_by_player ON records(player_id);

-- The run each connected player is in, so a restart of Warden loses nothing.
CREATE TABLE live_runs (
    server_id   INTEGER NOT NULL REFERENCES servers(id),
    login       TEXT NOT NULL,
    map_uid     TEXT NOT NULL,
    checkpoints BLOB NOT NULL,
    PRIMARY KEY (server_id, login)
) WITHOUT ROWID;

CREATE TABLE queue (
    server_id INTEGER NOT NULL REFERENCES servers(id),
    position  INTEGER NOT NULL,
    uid       TEXT NOT NULL,
    login     TEXT NOT NULL,
    PRIMARY KEY (server_id, position)
) WITHOUT ROWID;

-- Values of `rank`: 1 friend, 2 moderator. Master admins are in the configuration file.
CREATE TABLE ranks (
    login    TEXT PRIMARY KEY,
    rank     INTEGER NOT NULL CHECK (rank IN (1, 2)),
    given_by TEXT NOT NULL,
    given_at INTEGER NOT NULL
) WITHOUT ROWID;

-- `until` is NULL for a permanent ban.
CREATE TABLE bans (
    login     TEXT PRIMARY KEY,
    until     INTEGER,
    reason    TEXT NOT NULL DEFAULT '',
    banned_by TEXT NOT NULL,
    banned_at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE mutes (
    login    TEXT PRIMARY KEY,
    muted_by TEXT NOT NULL,
    muted_at INTEGER NOT NULL
) WITHOUT ROWID;

-- Logins from the shared TrackMania blacklist. `allowed` survives later imports.
CREATE TABLE shared_blacklist (
    login   TEXT PRIMARY KEY,
    allowed INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;

-- Seconds spent on a map. `mode` is 1 for driving, 2 for spectating.
CREATE TABLE play_time (
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    mode      INTEGER NOT NULL,
    seconds   INTEGER NOT NULL,
    last_at   INTEGER NOT NULL,
    PRIMARY KEY (map_id, player_id, mode)
) WITHOUT ROWID;

-- Map ratings: -3, -2, -1, 1, 2 or 3.
CREATE TABLE ratings (
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    player_id INTEGER NOT NULL REFERENCES players(id),
    score     INTEGER NOT NULL,
    PRIMARY KEY (map_id, player_id)
) WITHOUT ROWID;

-- Best time of each player between two checkpoints. `run_id` tells which run it
-- comes from, when known, so that a wrong run can be left out later.
CREATE TABLE sections (
    map_id    INTEGER NOT NULL REFERENCES maps(id),
    section   INTEGER NOT NULL,
    player_id INTEGER NOT NULL REFERENCES players(id),
    time      INTEGER NOT NULL,
    run_id    INTEGER REFERENCES runs(id),
    PRIMARY KEY (map_id, section, player_id)
) WITHOUT ROWID;

CREATE TABLE preferences (
    login TEXT NOT NULL,
    name  TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (login, name)
) WITHOUT ROWID;

-- Deliveries to Dedimania and tmrpg.com. A row leaves only once delivered.
CREATE TABLE outbox (
    id         INTEGER PRIMARY KEY,
    server_id  INTEGER NOT NULL REFERENCES servers(id),
    service    TEXT NOT NULL,
    -- A newer delivery with the same subject replaces a waiting one.
    subject    TEXT NOT NULL,
    payload    TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    not_before INTEGER NOT NULL DEFAULT 0,
    attempts   INTEGER NOT NULL DEFAULT 0,
    last_error TEXT NOT NULL DEFAULT '',
    given_up   INTEGER NOT NULL DEFAULT 0,
    UNIQUE (server_id, service, subject)
);
