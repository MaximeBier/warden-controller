-- The order of the checkpoints in a run read from its replay, 2 bytes each.
-- Empty when it did not tell, or was read before this was kept.
ALTER TABLE replay_times ADD COLUMN gates BLOB NOT NULL DEFAULT x'';
