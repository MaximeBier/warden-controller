-- TMX refused a request: nothing is read there without somebody asking before this.
CREATE TABLE tmx_rest (
    id    INTEGER PRIMARY KEY CHECK (id = 1),
    until INTEGER NOT NULL
);

-- Replays asked for when nobody waits, and all those asked for at tmrpg.com:
-- none is asked for twice. Also those that are not there.
CREATE TABLE replays_asked (
    map_id   INTEGER NOT NULL REFERENCES maps(id),
    -- 'tmx' or 'tmrpg'.
    site     TEXT NOT NULL,
    login    TEXT NOT NULL,
    time     INTEGER NOT NULL,
    at       INTEGER NOT NULL,
    -- 0: the site did not answer, 1: it sent the replay, 2: it did not have it.
    answered INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (map_id, site, login, time)
) WITHOUT ROWID;
CREATE INDEX replays_asked_at ON replays_asked(site, at);
