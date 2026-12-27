-- When the records in Rounds of a map were read at Dedimania. The checkpoints
-- found there are in `replay_times`.
CREATE TABLE rounds_read (
    map_id  INTEGER PRIMARY KEY REFERENCES maps(id),
    read_at INTEGER NOT NULL
);

-- The reminders of shorter commands come every time now, until they are turned off.
DELETE FROM preferences WHERE name LIKE 'shortcut:%';
