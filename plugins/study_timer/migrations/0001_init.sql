CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- A review and an undo name subjects and entries by id: the id of what is gone is never used again.
CREATE TABLE subjects (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  -- The name without spaces, in lower case: two subjects cannot share it, archived ones included.
  same TEXT NOT NULL UNIQUE,
  color INTEGER NOT NULL CHECK (color BETWEEN 0 AND 7),
  goal_min INTEGER CHECK (goal_min BETWEEN 1 AND 6000),
  archived INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  -- What was saved together is undone together.
  batch TEXT NOT NULL DEFAULT ''
) STRICT;

-- Moments are whole seconds since 1970 in UTC. Days are worked out in the time zone of the computer.
CREATE TABLE entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  subject_id INTEGER REFERENCES subjects (id) ON DELETE SET NULL,
  memo TEXT NOT NULL DEFAULT '',
  start_at INTEGER NOT NULL,
  -- Empty while it runs.
  end_at INTEGER CHECK (end_at > start_at),
  how TEXT NOT NULL CHECK (how IN ('timer', 'manual', 'text')),
  -- When the person last said that a long run goes on.
  kept_at INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX entries_start ON entries (start_at);
CREATE INDEX entries_subject ON entries (subject_id, start_at);
CREATE UNIQUE INDEX entries_running ON entries ((1)) WHERE end_at IS NULL;

CREATE TABLE reviews (
  from_day TEXT NOT NULL,
  to_day TEXT NOT NULL,
  body TEXT NOT NULL,
  -- Changes when an entry of these days changes.
  print TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (from_day, to_day)
) STRICT;
