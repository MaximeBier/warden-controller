-- The rankings of tmrpg.com, with everybody on them.
CREATE TABLE site_ranking (
    game     TEXT    NOT NULL,
    place    INTEGER NOT NULL,
    login    TEXT    NOT NULL,
    nickname TEXT    NOT NULL,
    points   INTEGER NOT NULL,
    average  REAL    NOT NULL,
    finished INTEGER NOT NULL,
    PRIMARY KEY (game, place)
) WITHOUT ROWID;

-- When each was asked for, whatever the answer.
CREATE TABLE site_ranking_asked (
    game TEXT PRIMARY KEY,
    at   INTEGER NOT NULL
);
