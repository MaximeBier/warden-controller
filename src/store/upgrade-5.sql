-- Awards of the map on TMX, NULL when TMX does not have it. Its number goes to
-- `maps.tmx_id`. Every map is asked for again, to fill both.
ALTER TABLE tmx_best ADD COLUMN awards INTEGER;
UPDATE tmx_best SET checked_at = 0;
-- Difficulty on tmrpg.com, known once the map was played.
ALTER TABLE maps ADD COLUMN stars INTEGER;
