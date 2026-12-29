-- Days are 'YYYY-MM-DD' of the computer's time zone. Amounts are hundredths, so 0.1 + 0.2 is 0.3.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE habits (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  emoji TEXT NOT NULL DEFAULT '',
  motto TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL CHECK (kind IN ('check', 'amount')),
  goal INTEGER NOT NULL CHECK (goal > 0),
  unit TEXT NOT NULL DEFAULT 'times',
  unit_name TEXT NOT NULL DEFAULT '',
  step INTEGER NOT NULL CHECK (step > 0),
  start TEXT NOT NULL,
  slot TEXT NOT NULL DEFAULT 'any' CHECK (slot IN ('morning', 'afternoon', 'evening', 'any')),
  -- JSON list of 'HH:MM'
  reminders TEXT NOT NULL DEFAULT '[]',
  archived INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0,
  ver INTEGER NOT NULL,
  created_at INTEGER NOT NULL
) STRICT;

-- How often, from the first day of the week it was changed in. The first one has since = '': from the beginning.
CREATE TABLE freqs (
  habit_id INTEGER NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
  since TEXT NOT NULL,
  type TEXT NOT NULL CHECK (type IN ('days', 'weekly', 'interval')),
  -- days: one bit for each weekday, Monday is 1
  days INTEGER NOT NULL DEFAULT 0,
  -- weekly: times a week; interval: every n days
  n INTEGER NOT NULL DEFAULT 0,
  -- interval: the day it counts from
  base TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (habit_id, since)
) STRICT;

-- Archived from the first day to the last; no last day while it is archived.
CREATE TABLE pauses (
  habit_id INTEGER NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
  from_day TEXT NOT NULL,
  to_day TEXT,
  PRIMARY KEY (habit_id, from_day)
) STRICT;

CREATE TABLE records (
  habit_id INTEGER NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  amount INTEGER NOT NULL DEFAULT 0 CHECK (amount >= 0),
  -- the goal of the day it was written
  goal INTEGER NOT NULL CHECK (goal > 0),
  mark TEXT NOT NULL DEFAULT '' CHECK (mark IN ('', 'missed', 'skipped')),
  note TEXT NOT NULL DEFAULT '',
  ver INTEGER NOT NULL,
  PRIMARY KEY (habit_id, day)
) STRICT;

-- What one press changed, to take it back.
CREATE TABLE undo (
  batch TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  items TEXT NOT NULL
) STRICT;

-- Reminders already shown.
CREATE TABLE told (
  habit_id INTEGER NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
  day TEXT NOT NULL,
  time TEXT NOT NULL,
  PRIMARY KEY (habit_id, day, time)
) STRICT;
