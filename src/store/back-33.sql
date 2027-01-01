-- From 33 to 32, with Warden stopped. Lost: when the pages of the players were read, and the records on them.
BEGIN;
DROP TABLE site_pages;
ALTER TABLE maps DROP COLUMN listed_record;
PRAGMA user_version = 32;
COMMIT;
