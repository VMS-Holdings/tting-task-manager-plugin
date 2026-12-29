CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- Amounts are whole numbers of the smallest unit of the currency. Months are `YYYY-MM`, days `YYYY-MM-DD`.
CREATE TABLE goals (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'other',
  target INTEGER NOT NULL CHECK (target > 0),
  due TEXT,
  monthly INTEGER CHECK (monthly > 0),
  memo TEXT NOT NULL DEFAULT '',
  paused TEXT,
  ended_on TEXT,
  ended_held INTEGER,
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  CHECK (due IS NULL OR monthly IS NULL)
) STRICT;

-- All money is in here: what a goal holds and what is not split yet are sums of these rows, in the order of `seq`.
-- `src` and `dst` are 'out', 'pool' or 'goal'. Every goal has one `start` row from its first day, which may be 0.
CREATE TABLE moves (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  batch TEXT NOT NULL,
  day TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('start', 'in', 'assign', 'move', 'spend', 'out')),
  src TEXT NOT NULL CHECK (src IN ('out', 'pool', 'goal')),
  src_goal INTEGER,
  src_name TEXT NOT NULL DEFAULT '',
  dst TEXT NOT NULL CHECK (dst IN ('out', 'pool', 'goal')),
  dst_goal INTEGER,
  dst_name TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL CHECK (amount > 0 OR (kind = 'start' AND amount = 0)),
  memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX moves_batch ON moves (batch);

-- What each save touched and what was there before, so that it can be taken back.
CREATE TABLE changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  token TEXT NOT NULL UNIQUE,
  body TEXT NOT NULL
) STRICT;
