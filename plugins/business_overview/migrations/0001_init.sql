CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- `key` is the name without spaces, marks and letter case: one name once in a month and a group.
-- Amounts are in the smallest unit of the currency, quantities in thousandths.
CREATE TABLE lines (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  month TEXT NOT NULL CHECK (month GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'),
  grp TEXT NOT NULL CHECK (grp IN ('sales', 'purchase', 'cogs', 'labor', 'other')),
  name TEXT NOT NULL,
  key TEXT NOT NULL,
  amount INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  UNIQUE (month, grp, key)
) STRICT;

-- A group the person said the month does not have: it counts as 0.
CREATE TABLE nones (
  month TEXT NOT NULL,
  grp TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (month, grp)
) STRICT;

CREATE TABLE people (
  month TEXT PRIMARY KEY,
  n INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- One list of receivables and one of stock a month, as of a day. `what` is `receivables` or `stock`.
CREATE TABLE lists (
  what TEXT NOT NULL CHECK (what IN ('receivables', 'stock')),
  month TEXT NOT NULL,
  as_of TEXT NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (what, month)
) STRICT;

CREATE TABLE receivables (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  month TEXT NOT NULL,
  name TEXT NOT NULL,
  key TEXT NOT NULL,
  balance INTEGER NOT NULL,
  oldest TEXT,
  sample INTEGER NOT NULL DEFAULT 0,
  UNIQUE (month, key)
) STRICT;

-- `amount` is only what was written apart from the price. Without it the amount is quantity by price.
CREATE TABLE stock (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  month TEXT NOT NULL,
  name TEXT NOT NULL,
  key TEXT NOT NULL,
  qty INTEGER NOT NULL,
  price INTEGER,
  amount INTEGER,
  sample INTEGER NOT NULL DEFAULT 0,
  UNIQUE (month, key)
) STRICT;

-- What holds for a product in every month.
CREATE TABLE items (
  key TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  safety INTEGER,
  not_stock INTEGER NOT NULL DEFAULT 0,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE todos (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  month TEXT NOT NULL,
  done_at INTEGER,
  at INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- `print` tells whether the numbers are still the ones the look was made from.
CREATE TABLE looks (
  month TEXT PRIMARY KEY,
  body TEXT NOT NULL,
  print TEXT NOT NULL,
  at INTEGER NOT NULL
) STRICT;
