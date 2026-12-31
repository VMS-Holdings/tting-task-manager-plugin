CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE reports (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  year INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  submitted TEXT,
  fix_asked TEXT,
  fix_due TEXT,
  fixed TEXT,
  approved INTEGER NOT NULL DEFAULT 0,
  done INTEGER NOT NULL DEFAULT 0,
  touched INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
) STRICT;
-- One report for a year. The made-up one may stand beside it.
CREATE UNIQUE INDEX reports_year ON reports (year) WHERE sample = 0;

-- One value for each `key` of src/catalog.rs. No row: the person has not filled it in, which is not the same as 0.
CREATE TABLE fields (
  report INTEGER NOT NULL REFERENCES reports (id),
  key TEXT NOT NULL,
  value TEXT NOT NULL,
  origin TEXT NOT NULL DEFAULT 'hand',
  material INTEGER,
  quote TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (report, key)
) STRICT;

-- Owners, meetings, services, staff and the other lists. `data` is checked by src/catalog.rs before it comes here.
CREATE TABLE lines (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  report INTEGER NOT NULL REFERENCES reports (id),
  kind TEXT NOT NULL,
  data TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  origin TEXT NOT NULL DEFAULT 'hand',
  material INTEGER,
  quote TEXT NOT NULL DEFAULT '',
  outer_id TEXT
) STRICT;
CREATE INDEX lines_of ON lines (report, kind, id);

CREATE TABLE materials (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  report INTEGER NOT NULL REFERENCES reports (id),
  name TEXT NOT NULL,
  type TEXT NOT NULL,
  text TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX materials_of ON materials (report);

CREATE TABLE files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  report INTEGER NOT NULL REFERENCES reports (id),
  doc TEXT NOT NULL,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  path TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_of ON files (report);

-- What a person said is fine. It counts only while `stamp`, the values it was said about, stays the same.
CREATE TABLE passed (
  report INTEGER NOT NULL REFERENCES reports (id),
  key TEXT NOT NULL,
  stamp TEXT NOT NULL,
  memo TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (report, key)
) STRICT;

-- Places in a text to look at: `unknown` (a draft says what no material says), `missing`, `number`.
CREATE TABLE remarks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  report INTEGER NOT NULL REFERENCES reports (id),
  key TEXT NOT NULL,
  kind TEXT NOT NULL,
  quote TEXT NOT NULL,
  said TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX remarks_of ON remarks (report, key);

-- Removed lines, for ten minutes.
CREATE TABLE removed (
  token TEXT PRIMARY KEY,
  data TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
