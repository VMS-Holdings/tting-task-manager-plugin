-- The kit keeps the language, the settings and a change counter here (kit/rust/src/db.rs).
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- Greetings from before this file have only a name.
ALTER TABLE greetings ADD COLUMN text TEXT NOT NULL DEFAULT '';
ALTER TABLE greetings ADD COLUMN sample INTEGER NOT NULL DEFAULT 0;
-- What was saved together is undone together.
ALTER TABLE greetings ADD COLUMN batch TEXT NOT NULL DEFAULT '';
