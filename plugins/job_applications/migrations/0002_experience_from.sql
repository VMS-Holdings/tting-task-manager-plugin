-- The plugin and the row an experience was taken from. One row is taken once.
ALTER TABLE experiences ADD COLUMN from_plugin TEXT;
ALTER TABLE experiences ADD COLUMN from_id TEXT;
CREATE UNIQUE INDEX experiences_from ON experiences (from_plugin, from_id);
