-- Days are `YYYY-MM-DD`. Times are minutes after midnight of the row's day: 1440 and more is the next day.
-- Counts of leave days are kept times 100. `sample` marks what came with the sample.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- AUTOINCREMENT: what is told about someone by number never falls to another one later.
CREATE TABLE staff (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  -- The name without spaces, in lower case.
  key TEXT NOT NULL UNIQUE,
  joined TEXT NOT NULL,
  last_day TEXT,
  -- 1 is Monday, 7 is Sunday: '12345'.
  weekdays TEXT NOT NULL,
  starts INTEGER NOT NULL,
  ends INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE records (
  id INTEGER PRIMARY KEY,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  came INTEGER,
  went INTEGER,
  rest INTEGER,
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  UNIQUE (staff, day),
  CHECK (came IS NOT NULL OR went IS NOT NULL)
) STRICT;
CREATE INDEX records_day ON records (day);

CREATE TABLE leaves (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('annual', 'am', 'pm', 'other')),
  -- The name of another kind of leave.
  label TEXT NOT NULL DEFAULT '',
  first TEXT NOT NULL,
  last TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK (state IN ('pending', 'approved', 'rejected', 'cancelled')),
  why TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX leaves_staff ON leaves (staff, first);

CREATE TABLE adjustments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  sign TEXT NOT NULL CHECK (sign IN ('add', 'used')),
  days INTEGER NOT NULL,
  day TEXT NOT NULL,
  -- The last day it can be used. Only for 'add'.
  until TEXT,
  note TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE holidays (
  day TEXT PRIMARY KEY,
  name TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- What the person has seen and found right: it is left out of the things to check.
CREATE TABLE seen (
  issue TEXT PRIMARY KEY,
  staff INTEGER REFERENCES staff (id) ON DELETE CASCADE
) STRICT;

-- The one table to check before anything is saved.
CREATE TABLE draft (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  body TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE reviews (
  month TEXT PRIMARY KEY,
  body TEXT NOT NULL
) STRICT;
