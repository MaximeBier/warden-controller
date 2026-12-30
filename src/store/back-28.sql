-- From 28 to 27, with Warden stopped. Lost: when the maps came out, which TMX tells again.
BEGIN;
ALTER TABLE tmx_best DROP COLUMN released;
PRAGMA user_version = 27;
COMMIT;
