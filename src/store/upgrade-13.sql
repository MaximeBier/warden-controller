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
