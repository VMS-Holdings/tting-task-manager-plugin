CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- One account, holding or loan. `amount`, `cost` and `value` are in the smallest unit of `currency`; `qty`, `avg`, `price` and `rate`
-- are decimals written as text, so nothing is lost. What is left of a loan is above zero.
CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('cash', 'invest', 'other', 'loan')),
  name TEXT NOT NULL CHECK (name <> ''),
  place TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '',
  currency TEXT NOT NULL,
  mode TEXT CHECK (mode IN ('units', 'total')),
  amount INTEGER CHECK (amount BETWEEN 0 AND 10000000000000),
  qty TEXT,
  avg TEXT,
  price TEXT,
  cost INTEGER CHECK (cost BETWEEN 0 AND 10000000000000),
  value INTEGER CHECK (value BETWEEN 0 AND 10000000000000),
  rate TEXT,
  end_date TEXT CHECK (end_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  checked_on TEXT NOT NULL,
  -- It was there before the person wrote it down: not money they put aside since.
  existing INTEGER NOT NULL DEFAULT 0,
  closed_on TEXT,
  -- What it was worth when it was closed, in `currency`.
  closed_value INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK ((kind = 'invest') = (mode IS NOT NULL)),
  CHECK ((kind = 'invest') = (amount IS NULL))
) STRICT;

-- `value`: how much of the base currency one unit of `currency` is.
CREATE TABLE rates (
  currency TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  set_on TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- A copy of every open item on a day. `rates` is a JSON object of currency and value.
CREATE TABLE records (
  date TEXT PRIMARY KEY CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  rates TEXT NOT NULL
) STRICT;
CREATE TABLE record_items (
  date TEXT NOT NULL REFERENCES records (date) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  mode TEXT,
  amount INTEGER,
  qty TEXT,
  avg TEXT,
  price TEXT,
  cost INTEGER,
  value INTEGER,
  PRIMARY KEY (date, item_id)
) STRICT;
CREATE INDEX record_items_item ON record_items (item_id);

-- `print` tells whether the numbers are still the ones the cards were made from.
CREATE TABLE looks (
  a TEXT NOT NULL,
  b TEXT NOT NULL,
  body TEXT NOT NULL,
  print TEXT NOT NULL,
  PRIMARY KEY (a, b)
) STRICT;

-- What the last change can be taken back to. Only the newest is kept.
CREATE TABLE undo (
  token TEXT PRIMARY KEY,
  rev INTEGER NOT NULL,
  body TEXT NOT NULL
) STRICT;
