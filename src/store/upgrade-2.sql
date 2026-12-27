-- Checkpoints of runs published on TMX, for records that come without any.
-- `checkpoints` is empty when TMX did not have them at `checked_at`.
CREATE TABLE replay_times (
    map_id      INTEGER NOT NULL REFERENCES maps(id),
    login       TEXT NOT NULL,
    time        INTEGER NOT NULL,
    checkpoints BLOB NOT NULL,
    checked_at  INTEGER NOT NULL,
    PRIMARY KEY (map_id, login, time)
) WITHOUT ROWID;
