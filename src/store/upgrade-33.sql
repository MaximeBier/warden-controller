-- The world record in milliseconds, from the page of a player on tmrpg.com. NULL once the ranks of
-- the map are read after it.
ALTER TABLE maps ADD COLUMN listed_record INTEGER;

-- When the page of a player was asked for, whatever the answer, and when it was read, 0 for never.
CREATE TABLE site_pages (
    game     TEXT    NOT NULL,
    login    TEXT    NOT NULL,
    asked_at INTEGER NOT NULL,
    read_at  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (game, login)
) WITHOUT ROWID;
