-- Which replays tmrpg.com has and has not, and when that was known.
CREATE TABLE site_files (
    map_id INTEGER NOT NULL REFERENCES maps(id),
    login  TEXT    NOT NULL,
    time   INTEGER NOT NULL,
    upload TEXT    NOT NULL,
    there  INTEGER NOT NULL,
    at     INTEGER NOT NULL,
    PRIMARY KEY (map_id, login, time, upload)
) WITHOUT ROWID;
-- To count the questions of a day.
CREATE INDEX site_files_at ON site_files(at);
INSERT INTO site_files SELECT map_id, login, time, 'tmrpg', 1, 0 FROM site_replays;
DROP TABLE site_replays;
