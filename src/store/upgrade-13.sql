-- Times of whole runs are read from `runs`: only those XAseco knew without
-- their run stay here.
DELETE FROM sections WHERE run_id IS NOT NULL;

-- What moderators decided about a time in a section, against the automatic rule.
CREATE TABLE section_choices (
    map_id     INTEGER NOT NULL REFERENCES maps(id),
    player_id  INTEGER NOT NULL REFERENCES players(id),
    section    INTEGER NOT NULL,
    time       INTEGER NOT NULL,
    kept       INTEGER NOT NULL,
    decided_by TEXT NOT NULL,
    decided_at INTEGER NOT NULL,
    PRIMARY KEY (map_id, player_id, section, time)
) WITHOUT ROWID;

-- 1 when tmrpg.com has the map, 0 when it does not, empty when nobody asked yet.
ALTER TABLE maps ADD COLUMN on_tmrpg INTEGER;
UPDATE maps SET on_tmrpg = 1 WHERE stars IS NOT NULL OR id IN (SELECT map_id FROM rpg_ranks);
