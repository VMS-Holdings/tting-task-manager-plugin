CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

-- One calculation is one document: undo puts back the whole of it. The other columns are read from it on every save, for the list.
CREATE TABLE calcs (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  doc        TEXT NOT NULL CHECK (json_valid(doc)),
  v          INTEGER NOT NULL DEFAULT 1,
  sample     INTEGER NOT NULL DEFAULT 0,
  name       TEXT NOT NULL,
  vessel     TEXT NOT NULL DEFAULT '',
  voyage     TEXT NOT NULL DEFAULT '',
  party      TEXT NOT NULL DEFAULT '',
  brief      TEXT NOT NULL CHECK (json_valid(brief)),
  ended_on   TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX calcs_updated ON calcs (updated_at DESC);
CREATE INDEX calcs_ended ON calcs (ended_on);

-- What a calculation was before a change (`redo` 0) or before it was taken back (`redo` 1). The newest 50 of each stay.
CREATE TABLE history (
  id   INTEGER PRIMARY KEY AUTOINCREMENT,
  calc INTEGER NOT NULL REFERENCES calcs (id) ON DELETE CASCADE,
  redo INTEGER NOT NULL DEFAULT 0,
  doc  TEXT NOT NULL
) STRICT;
CREATE INDEX history_calc ON history (calc, redo, id);

CREATE TABLE terms (
  id       INTEGER PRIMARY KEY AUTOINCREMENT,
  name     TEXT NOT NULL,
  windows  TEXT NOT NULL CHECK (json_valid(windows)),
  holidays INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE holidays (
  country TEXT NOT NULL,
  year    INTEGER NOT NULL,
  days    TEXT NOT NULL CHECK (json_valid(days)),
  got_at  INTEGER NOT NULL,
  PRIMARY KEY (country, year)
) STRICT;

-- The letterhead and signature pictures: 'logo' and 'sign'.
CREATE TABLE pictures (
  name TEXT PRIMARY KEY,
  mime TEXT NOT NULL,
  body BLOB NOT NULL
) STRICT;
