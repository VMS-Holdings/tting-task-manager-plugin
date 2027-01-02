CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- Every checklist, inspection, risk, permit and so on is one row. What only one kind has is JSON in `data`.
CREATE TABLE records (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  no TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  archived INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;
CREATE INDEX records_kind ON records (kind, archived, updated);

-- The last number given of each kind. A number is never given twice, also after its record is deleted.
CREATE TABLE numbers (kind TEXT PRIMARY KEY, last INTEGER NOT NULL) STRICT;

CREATE TABLE history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  record INTEGER NOT NULL REFERENCES records (id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  who TEXT NOT NULL DEFAULT '',
  what TEXT NOT NULL,
  vars TEXT NOT NULL DEFAULT '{}',
  field TEXT,
  old TEXT,
  new TEXT
) STRICT;
CREATE INDEX history_record ON history (record, id);

CREATE TABLE files (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  mime TEXT NOT NULL,
  bytes BLOB NOT NULL,
  at INTEGER NOT NULL
) STRICT;

-- Notices already shown, so that each comes once.
CREATE TABLE told (key TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT;
