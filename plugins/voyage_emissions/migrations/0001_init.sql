CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE ships (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  imo TEXT UNIQUE,
  kind TEXT NOT NULL,
  gt INTEGER NOT NULL,
  dwt INTEGER,
  ice TEXT NOT NULL DEFAULT '',
  lng_main TEXT NOT NULL DEFAULT '',
  lng_aux TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- id is '<ship>:<year>'. carry is tonnes of CO2 equivalent, below zero for a deficit.
CREATE TABLE ship_years (
  id TEXT PRIMARY KEY,
  ship INTEGER NOT NULL,
  year INTEGER NOT NULL,
  carry REAL NOT NULL DEFAULT 0,
  deficits INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- at: minutes since 1970 in UTC. dist: tenths of a nautical mile since the report before.
-- used: [{"f":fuel,"m":machine,"kg":n}] since the report before. rob and taken: [{"f":fuel,"kg":n}].
CREATE TABLE reports (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ship INTEGER NOT NULL,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  port TEXT NOT NULL DEFAULT '',
  to_port TEXT NOT NULL DEFAULT '',
  purpose TEXT NOT NULL DEFAULT '',
  dist INTEGER,
  cargo REAL,
  shore INTEGER,
  voyage_no TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  used TEXT NOT NULL DEFAULT '[]',
  rob TEXT NOT NULL DEFAULT '[]',
  taken TEXT NOT NULL DEFAULT '[]',
  via TEXT NOT NULL DEFAULT 'form',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  UNIQUE (ship, at)
) STRICT;

-- The person's own fuels, and the slip a person gave a built-in LPG (then only slip is read).
CREATE TABLE fuels (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  class TEXT NOT NULL,
  co2 REAL NOT NULL,
  ch4 REAL NOT NULL,
  n2o REAL NOT NULL,
  slip REAL,
  lcv REAL NOT NULL,
  e REAL,
  certified INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- used: '' when not given, else like in reports.
CREATE TABLE offhires (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ship INTEGER NOT NULL,
  start INTEGER NOT NULL,
  stop INTEGER NOT NULL,
  reason TEXT NOT NULL,
  used TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- share: hundredths of a percent.
CREATE TABLE parties (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ship INTEGER NOT NULL,
  name TEXT NOT NULL,
  start INTEGER NOT NULL,
  stop INTEGER,
  share INTEGER NOT NULL,
  eu INTEGER NOT NULL DEFAULT 1,
  uk INTEGER NOT NULL DEFAULT 0,
  fueleu INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- id is '<check>:<report>:<rev of the report>', so an edited report is checked again.
CREATE TABLE confirms (
  id TEXT PRIMARY KEY,
  ship INTEGER NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- ask: what the statement was asked for. figures: the numbers as they were then.
CREATE TABLE statements (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  no TEXT NOT NULL,
  version INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL,
  ask TEXT NOT NULL,
  figures TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  lang TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft',
  replaced_by INTEGER,
  made INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1
) STRICT;

-- What one action changed, to take it back.
CREATE TABLE undo (
  id TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  data TEXT NOT NULL
) STRICT;
