-- From 27 to 26, with Warden stopped. Lost: which replays were asked for, and the rest TMX was left in.
BEGIN;
DROP TABLE replays_asked;
DROP TABLE tmx_rest;
PRAGMA user_version = 26;
COMMIT;
