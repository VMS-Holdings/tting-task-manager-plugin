CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

CREATE TABLE subs (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT 'other',
  -- In the smallest unit of the currency.
  amount INTEGER NOT NULL CHECK (amount > 0),
  currency TEXT NOT NULL,
  every INTEGER NOT NULL DEFAULT 1 CHECK (every BETWEEN 1 AND 99),
  unit TEXT NOT NULL DEFAULT 'month' CHECK (unit IN ('day', 'week', 'month', 'year')),
  -- The next payment when it was saved. Later ones are counted from it. Without autorenew, the day it ends.
  anchor TEXT,
  -- The day of the month it was made for, 1 to 31: a payment of the 31st goes back to the 31st after February.
  anchor_day INTEGER CHECK (anchor_day BETWEEN 1 AND 31),
  -- Free until the anchor.
  trial INTEGER NOT NULL DEFAULT 0,
  autorenew INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'to_cancel', 'cancelled')),
  kept_on TEXT,
  to_cancel_on TEXT,
  cancelled_on TEXT,
  usage TEXT CHECK (usage IN ('often', 'sometimes', 'rarely')),
  -- The amount before it went up.
  was_amount INTEGER,
  url TEXT NOT NULL DEFAULT '',
  -- Days before the payment. 0: no notice.
  remind INTEGER NOT NULL DEFAULT 7,
  -- The payment the person was told about last.
  reminded_for TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  -- What was saved together is undone together.
  batch TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

-- One unit of `currency` in the main currency, in millionths.
CREATE TABLE rates (
  currency TEXT PRIMARY KEY,
  micro INTEGER NOT NULL CHECK (micro > 0)
) STRICT;
