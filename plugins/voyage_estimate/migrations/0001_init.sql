CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- `sample`: 0 mine, 1 made up, 2 made up and changed by the person since. `deleted_at`: in the trash.
CREATE TABLE estimates (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  main_id INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;

-- `body` is the whole sheet. `brief` is what lists and searches need of it, written with it.
CREATE TABLE options (
  id INTEGER PRIMARY KEY,
  estimate_id INTEGER NOT NULL REFERENCES estimates(id) ON DELETE CASCADE,
  position REAL NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('voyage', 'relet', 'tc')),
  body TEXT NOT NULL,
  brief TEXT NOT NULL DEFAULT '{}',
  seq INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX options_estimate ON options (estimate_id, position);

-- `first` is the estimate as it was handed over and never changes. `body` starts as a copy of it and holds the records.
CREATE TABLE voyages (
  id INTEGER PRIMARY KEY,
  no TEXT NOT NULL,
  option_id INTEGER,
  kind TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'ready', 'done')),
  first TEXT NOT NULL,
  body TEXT NOT NULL,
  brief TEXT NOT NULL DEFAULT '{}',
  seq INTEGER NOT NULL DEFAULT 0,
  told REAL,
  alert TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE offhires (
  id INTEGER PRIMARY KEY,
  voyage_id INTEGER NOT NULL REFERENCES voyages(id) ON DELETE CASCADE,
  body TEXT NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX offhires_voyage ON offhires (voyage_id);

-- `body`: { body, offhires } of the voyage on that day.
CREATE TABLE milestones (
  id INTEGER PRIMARY KEY,
  voyage_id INTEGER NOT NULL REFERENCES voyages(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  body TEXT NOT NULL,
  seq INTEGER NOT NULL DEFAULT 0,
  taken_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX milestones_voyage ON milestones (voyage_id, taken_at);

-- One row for each edit of a sheet: [{ path, old, new }]. `seq` of the sheet is the last one in it; those after it can be done again.
CREATE TABLE edits (
  doc TEXT NOT NULL,
  seq INTEGER NOT NULL,
  changes TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (doc, seq)
) STRICT;

CREATE TABLE vessels (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  body TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;

-- The person's own ports. The ports that come with the plugin are in the server; `hidden_ports` are those the person put away.
CREATE TABLE ports (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  country TEXT NOT NULL DEFAULT '',
  lat REAL,
  lon REAL,
  tz TEXT NOT NULL DEFAULT '',
  zone INTEGER NOT NULL DEFAULT 0,
  deleted_at INTEGER
) STRICT;
CREATE TABLE hidden_ports (name TEXT PRIMARY KEY) STRICT;

-- Distances the person wrote or recorded. `a` < `b`. `canals`: 'suez,panama'.
CREATE TABLE distances (
  id INTEGER PRIMARY KEY,
  a TEXT NOT NULL,
  b TEXT NOT NULL,
  canals TEXT NOT NULL,
  miles REAL NOT NULL,
  zone_miles REAL NOT NULL DEFAULT 0,
  at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX distances_pair ON distances (a, b);
