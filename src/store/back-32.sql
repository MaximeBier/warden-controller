-- From 32 to 31, with Warden stopped. Lost: the times on tmrpg.com, which come back as the ranks are read again.
BEGIN;
ALTER TABLE rpg_ranks DROP COLUMN time;
ALTER TABLE maps DROP COLUMN part;
PRAGMA user_version = 31;
COMMIT;
