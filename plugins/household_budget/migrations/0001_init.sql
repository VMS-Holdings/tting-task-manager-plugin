CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;

-- `amount` is in the smallest unit of the currency. A refund is an expense below zero.
CREATE TABLE entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL CHECK (kind IN ('expense', 'income')),
  date TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  time TEXT CHECK (time GLOB '[0-9][0-9]:[0-9][0-9]'),
  amount INTEGER NOT NULL CHECK (amount <> 0 AND abs(amount) <= 1000000000000 AND (kind = 'expense' OR amount > 0)),
  category TEXT NOT NULL,
  method TEXT CHECK (method IN ('cash', 'card', 'bank')),
  memo TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  batch TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX entries_date ON entries (date);
CREATE INDEX entries_batch ON entries (batch);

-- `target` is `total` or an expense category.
CREATE TABLE budgets (
  target TEXT PRIMARY KEY,
  amount INTEGER NOT NULL CHECK (amount > 0),
  sample INTEGER NOT NULL DEFAULT 0
) STRICT;

-- The category a person chose for a memo.
CREATE TABLE learned (
  kind TEXT NOT NULL,
  memo TEXT NOT NULL,
  category TEXT NOT NULL,
  PRIMARY KEY (kind, memo)
) STRICT;

-- `print` tells whether the entries and budgets are still the ones the cards were made from.
CREATE TABLE looks (
  month TEXT PRIMARY KEY,
  body TEXT NOT NULL,
  print TEXT NOT NULL
) STRICT;
