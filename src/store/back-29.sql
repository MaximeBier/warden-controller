-- From 29 to 28, with Warden stopped. Lost: the first places on tmrpg.com, which its ranking tells again.
BEGIN;
ALTER TABLE site_ranking DROP COLUMN first;
ALTER TABLE site_ranking DROP COLUMN second;
ALTER TABLE site_ranking DROP COLUMN third;
PRAGMA user_version = 28;
COMMIT;
