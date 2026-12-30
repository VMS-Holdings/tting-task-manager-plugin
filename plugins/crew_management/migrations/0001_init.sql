-- Dates are `YYYY-MM-DD` with no time. Every row people edit has `rev` (one more on each change) and `sample` (made up).
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE vessels (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
);

-- How many of a rank a vessel has. No row: none.
CREATE TABLE seats (
  vessel_id INTEGER NOT NULL REFERENCES vessels (id) ON DELETE CASCADE,
  rank TEXT NOT NULL,
  n INTEGER NOT NULL,
  PRIMARY KEY (vessel_id, rank)
);

CREATE TABLE people (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  code TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL DEFAULT '',
  name_en TEXT NOT NULL DEFAULT '',
  rank TEXT NOT NULL,
  agency TEXT NOT NULL DEFAULT '',
  nationality TEXT NOT NULL DEFAULT '',
  joined TEXT,
  born TEXT,
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  mobile TEXT NOT NULL DEFAULT '',
  emergency TEXT NOT NULL DEFAULT '',
  address TEXT NOT NULL DEFAULT '',
  address_en TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  -- A file under the data folder.
  photo TEXT,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
);

-- `key` names the built-in ones, whose name follows the language until a person renames it.
CREATE TABLE cert_types (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  key TEXT UNIQUE,
  name TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL,
  needed TEXT NOT NULL,
  rev INTEGER NOT NULL DEFAULT 1
);
INSERT INTO cert_types (key, kind, needed) VALUES
  ('license', 'license', 'officers'), ('radio', 'license', 'none'), ('passport', 'paper', 'all'), ('seaman_book', 'paper', 'all'),
  ('medical', 'paper', 'all'), ('contract', 'contract', 'all'), ('safety', 'training', 'none'), ('rights', 'training', 'none'),
  ('alcohol', 'paper', 'none'), ('chemical', 'paper', 'none'), ('appointment', 'appointment', 'none');

-- `replaced_by`: the renewal that took its place. Those with one are history only.
CREATE TABLE certs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  person_id INTEGER NOT NULL REFERENCES people (id) ON DELETE CASCADE,
  type_id INTEGER NOT NULL REFERENCES cert_types (id),
  issued TEXT,
  expires TEXT,
  number TEXT NOT NULL DEFAULT '',
  replaced_by INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX certs_person ON certs (person_id, type_id);
CREATE INDEX certs_expires ON certs (expires) WHERE replaced_by IS NULL;

CREATE TABLE copies (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  cert_id INTEGER NOT NULL REFERENCES certs (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  -- A file under the data folder.
  file TEXT NOT NULL,
  mime TEXT NOT NULL,
  size INTEGER NOT NULL
);
CREATE INDEX copies_cert ON copies (cert_id);

-- One person in one seat, once. The names are kept, so the past stays readable after the person or the vessel is gone.
CREATE TABLE stints (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  person_id INTEGER REFERENCES people (id) ON DELETE SET NULL,
  person_name TEXT NOT NULL,
  person_code TEXT NOT NULL,
  agency TEXT NOT NULL DEFAULT '',
  vessel_id INTEGER REFERENCES vessels (id) ON DELETE SET NULL,
  vessel_name TEXT NOT NULL,
  rank TEXT NOT NULL,
  seat INTEGER NOT NULL,
  on_date TEXT NOT NULL,
  due TEXT,
  off_date TEXT,
  status TEXT NOT NULL CHECK (status IN ('planned', 'aboard', 'done')),
  -- The stay this one follows.
  prev_id INTEGER,
  rev INTEGER NOT NULL DEFAULT 1,
  sample INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX stints_seat ON stints (vessel_id, rank, seat, on_date);
CREATE INDEX stints_person ON stints (person_id, on_date);
CREATE UNIQUE INDEX stints_prev ON stints (prev_id) WHERE prev_id IS NOT NULL;

CREATE TABLE moves (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  stint_id INTEGER NOT NULL REFERENCES stints (id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('on', 'off')),
  -- The undo token of the change that made it.
  batch TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX moves_stint ON moves (stint_id);

-- What a change replaced, row by row. `before` NULL: the row was new. `after_rev` NULL: the row was deleted.
CREATE TABLE journal (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  token TEXT NOT NULL,
  at INTEGER NOT NULL,
  tbl TEXT NOT NULL,
  row_id INTEGER NOT NULL,
  before TEXT,
  after_rev INTEGER
);
CREATE INDEX journal_token ON journal (token);

-- Files whose row is gone. They are deleted once the undo time is over.
CREATE TABLE trash (file TEXT PRIMARY KEY, at INTEGER NOT NULL);
