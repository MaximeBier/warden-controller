-- First, second and third places on a ranking of tmrpg.com. NULL until it is read again.
ALTER TABLE site_ranking ADD COLUMN first INTEGER;
ALTER TABLE site_ranking ADD COLUMN second INTEGER;
ALTER TABLE site_ranking ADD COLUMN third INTEGER;
