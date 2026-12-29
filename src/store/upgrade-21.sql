-- When the ranks of a track on tmrpg.com were read. Nothing: before this was kept.
ALTER TABLE maps ADD COLUMN ranks_at INTEGER;

-- When the latest records of each game were asked for, whatever the answer.
CREATE TABLE site_activity_asked (
    game TEXT PRIMARY KEY,
    at   INTEGER NOT NULL
);
