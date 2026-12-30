-- When TMX got the map first, in days since 1970. NULL until TMX is asked again, or when it does not tell.
ALTER TABLE tmx_best ADD COLUMN released INTEGER;
