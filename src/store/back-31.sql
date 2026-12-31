-- From 31 to 30, with Warden stopped. Lost: which accounts are of the same player.
BEGIN;
DROP VIEW best_records;
DROP VIEW same_player;
DROP TABLE accounts;
PRAGMA user_version = 30;
COMMIT;
