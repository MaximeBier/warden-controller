-- From 30 to 29, with Warden stopped. Lost: the visits before Warden, which `warden visits` imports again.
BEGIN;
DROP TABLE visits_before;
PRAGMA user_version = 29;
COMMIT;
