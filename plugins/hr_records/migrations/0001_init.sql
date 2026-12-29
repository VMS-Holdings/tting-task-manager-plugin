CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- 1 is the company. Its empty name is shown as the default of the app's language.
CREATE TABLE orgs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  parent INTEGER REFERENCES orgs (id),
  about TEXT NOT NULL DEFAULT '',
  starts TEXT,
  ends TEXT,
  pos INTEGER NOT NULL DEFAULT 0,
  batch INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO orgs (id, name) VALUES (1, '');

-- What was registered together. `info` is what it changed in people, to take it back.
CREATE TABLE batches (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  at INTEGER NOT NULL,
  notice TEXT NOT NULL DEFAULT 'null',
  info TEXT NOT NULL DEFAULT '[]',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- `base` is what a person was hired as. Joining is this row, not a move.
CREATE TABLE people (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  number TEXT UNIQUE,
  joined TEXT NOT NULL,
  base TEXT NOT NULL,
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  probation TEXT,
  contract TEXT,
  memo TEXT NOT NULL DEFAULT '',
  labels TEXT NOT NULL DEFAULT '[]',
  quote TEXT NOT NULL DEFAULT '',
  edited INTEGER NOT NULL DEFAULT 0,
  batch INTEGER,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- `changed` holds only the fields that change. What was before is always computed.
CREATE TABLE moves (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  batch INTEGER NOT NULL REFERENCES batches (id),
  person INTEGER NOT NULL REFERENCES people (id),
  kind TEXT NOT NULL CHECK (kind IN ('change', 'leave', 'return', 'exit', 'note')),
  date TEXT NOT NULL,
  changed TEXT NOT NULL DEFAULT '{}',
  leave TEXT NOT NULL DEFAULT '',
  until TEXT,
  reason TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  labels TEXT NOT NULL DEFAULT '[]',
  quote TEXT NOT NULL DEFAULT '',
  edited INTEGER NOT NULL DEFAULT 0,
  canceled INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX moves_person ON moves (person);
CREATE INDEX moves_batch ON moves (batch);
