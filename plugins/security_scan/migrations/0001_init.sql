CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE targets (
  id INTEGER PRIMARY KEY,
  value TEXT NOT NULL UNIQUE,
  confirmed_at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE scans (
  id INTEGER PRIMARY KEY,
  target_id INTEGER NOT NULL REFERENCES targets(id) ON DELETE CASCADE,
  level TEXT NOT NULL,
  status TEXT NOT NULL,
  error TEXT,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  seen TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX scans_target ON scans (target_id, id);
CREATE TABLE findings (
  id INTEGER PRIMARY KEY,
  target_id INTEGER NOT NULL REFERENCES targets(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  level TEXT NOT NULL,
  name TEXT NOT NULL,
  severity INTEGER NOT NULL,
  confidence TEXT NOT NULL,
  detail TEXT NOT NULL,
  url TEXT NOT NULL,
  module TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open',
  first_at INTEGER NOT NULL,
  last_at INTEGER NOT NULL,
  advice TEXT,
  task TEXT,
  UNIQUE (target_id, key)
);
CREATE TABLE notes (name TEXT PRIMARY KEY, text TEXT NOT NULL, at INTEGER NOT NULL);
