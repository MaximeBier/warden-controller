-- The time behind each rank on tmrpg.com. NULL until the ranks of the map are read again.
ALTER TABLE rpg_ranks ADD COLUMN time INTEGER;

-- The part of tmrpg.com with the map: 'tmnf' or 'tmnf-mini'. NULL until then too.
ALTER TABLE maps ADD COLUMN part TEXT;
