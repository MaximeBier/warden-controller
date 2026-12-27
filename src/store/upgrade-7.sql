-- Ranks on tmrpg.com as they were when the map was last played here.
CREATE TABLE rpg_ranks (
    map_id INTEGER NOT NULL REFERENCES maps(id),
    login  TEXT NOT NULL,
    rank   INTEGER NOT NULL,
    PRIMARY KEY (map_id, login)
) WITHOUT ROWID;
CREATE INDEX rpg_ranks_by_login ON rpg_ranks(login);
