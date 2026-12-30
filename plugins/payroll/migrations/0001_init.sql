CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE staff (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  number TEXT NOT NULL DEFAULT '',
  dept TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  joined TEXT NOT NULL,
  left_on TEXT,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX staff_number ON staff (number) WHERE number <> '';

-- What a person is paid from a month on. `data` is JSON.
CREATE TABLE terms (
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  since TEXT NOT NULL,
  data TEXT NOT NULL,
  PRIMARY KEY (staff, since)
) STRICT;

-- `code` marks the ones that come with the plugin. Without a name they are called what the language of the app calls them.
CREATE TABLE items (
  id INTEGER PRIMARY KEY,
  code TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL DEFAULT '',
  side TEXT NOT NULL,
  kind TEXT NOT NULL,
  own INTEGER NOT NULL DEFAULT 0,
  times INTEGER NOT NULL DEFAULT 100,
  ordinary INTEGER NOT NULL DEFAULT 0,
  free TEXT NOT NULL DEFAULT '',
  active INTEGER NOT NULL DEFAULT 1,
  place INTEGER NOT NULL
) STRICT;

CREATE TABLE rates (
  since TEXT PRIMARY KEY,
  data TEXT NOT NULL
) STRICT;

-- `frozen` is everything a closed ledger showed when it was closed.
CREATE TABLE ledgers (
  month TEXT PRIMARY KEY,
  pay_day TEXT NOT NULL,
  closed_at INTEGER,
  frozen TEXT,
  totals TEXT,
  left_out TEXT NOT NULL DEFAULT '[]',
  seen TEXT NOT NULL DEFAULT '{}',
  memo TEXT NOT NULL DEFAULT '',
  word TEXT NOT NULL DEFAULT '',
  review TEXT,
  undo TEXT,
  draft TEXT,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Hours and days in hundredths, money in won.
CREATE TABLE records (
  month TEXT NOT NULL REFERENCES ledgers (month) ON DELETE CASCADE,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  item INTEGER NOT NULL REFERENCES items (id),
  value INTEGER NOT NULL,
  quotes TEXT NOT NULL DEFAULT '[]',
  PRIMARY KEY (month, staff, item)
) STRICT;

CREATE TABLE amounts (
  month TEXT NOT NULL REFERENCES ledgers (month) ON DELETE CASCADE,
  staff INTEGER NOT NULL REFERENCES staff (id) ON DELETE CASCADE,
  item INTEGER NOT NULL REFERENCES items (id),
  amount INTEGER NOT NULL,
  why TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (month, staff, item)
) STRICT;
