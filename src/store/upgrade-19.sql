-- Records whose replay is known to be on tmrpg.com: Warden sent it or read it there.
CREATE TABLE site_replays (
    map_id INTEGER NOT NULL REFERENCES maps(id),
    login  TEXT    NOT NULL,
    time   INTEGER NOT NULL,
    PRIMARY KEY (map_id, login, time)
) WITHOUT ROWID;
