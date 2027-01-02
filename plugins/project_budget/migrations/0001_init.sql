-- Amounts are whole hundredths of the currency. Days are 'YYYY-MM-DD'. `rev` counts the changes of one row.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
CREATE TABLE projects (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  start_month INTEGER NOT NULL DEFAULT 1 CHECK (start_month BETWEEN 1 AND 12),
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
CREATE TABLE funds (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
-- Budget items, a tree of up to four levels. Only an item with nothing under it holds amounts.
CREATE TABLE accounts (
  id INTEGER PRIMARY KEY,
  side TEXT NOT NULL CHECK (side IN ('out', 'in')),
  parent INTEGER REFERENCES accounts (id),
  name TEXT NOT NULL,
  pos INTEGER NOT NULL,
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX accounts_name ON accounts (side, coalesce(parent, 0), name);
-- The first budget. `year` is the year the fiscal year begins in.
CREATE TABLE budgets (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id),
  year INTEGER NOT NULL,
  account INTEGER NOT NULL REFERENCES accounts (id),
  fund INTEGER NOT NULL REFERENCES funds (id),
  amount INTEGER NOT NULL CHECK (amount >= 0),
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL,
  UNIQUE (project, year, account, fund)
) STRICT;
CREATE TABLE changes (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id),
  year INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('adjust', 'move')),
  title TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'wait' CHECK (status IN ('wait', 'ok')),
  approved_on TEXT NOT NULL DEFAULT '',
  approve_note TEXT NOT NULL DEFAULT '',
  -- The approval day read from a document. It only fills the approval window.
  hint_on TEXT NOT NULL DEFAULT '',
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
CREATE TABLE change_lines (
  id INTEGER PRIMARY KEY,
  change INTEGER NOT NULL REFERENCES changes (id),
  account INTEGER NOT NULL REFERENCES accounts (id),
  fund INTEGER NOT NULL REFERENCES funds (id),
  amount INTEGER NOT NULL
) STRICT;
CREATE INDEX change_lines_change ON change_lines (change);
CREATE TABLE orders (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id),
  year INTEGER NOT NULL,
  account INTEGER NOT NULL REFERENCES accounts (id),
  fund INTEGER NOT NULL REFERENCES funds (id),
  day TEXT NOT NULL,
  vendor TEXT NOT NULL DEFAULT '',
  what TEXT NOT NULL DEFAULT '',
  no TEXT NOT NULL DEFAULT '',
  amount INTEGER NOT NULL CHECK (amount > 0),
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed', 'canceled')),
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL
) STRICT;
CREATE INDEX orders_cell ON orders (project, year);
-- A payment of an order carries the project, year, item and fund of the order.
CREATE TABLE spends (
  id INTEGER PRIMARY KEY,
  project INTEGER NOT NULL REFERENCES projects (id),
  year INTEGER NOT NULL,
  account INTEGER NOT NULL REFERENCES accounts (id),
  fund INTEGER NOT NULL REFERENCES funds (id),
  no INTEGER NOT NULL,
  day TEXT NOT NULL,
  amount INTEGER NOT NULL CHECK (amount > 0),
  refund INTEGER NOT NULL DEFAULT 0,
  what TEXT NOT NULL DEFAULT '',
  vendor TEXT NOT NULL DEFAULT '',
  order_id INTEGER REFERENCES orders (id),
  sample INTEGER NOT NULL DEFAULT 0,
  rev INTEGER NOT NULL DEFAULT 1,
  made INTEGER NOT NULL,
  changed INTEGER NOT NULL,
  UNIQUE (project, year, no)
) STRICT;
CREATE INDEX spends_order ON spends (order_id);
CREATE INDEX spends_vendor ON spends (vendor);
-- What each saved batch did, row by row, so that it can be taken back: a row as it was and as it became.
CREATE TABLE journal (
  id INTEGER PRIMARY KEY,
  batch TEXT NOT NULL,
  tbl TEXT NOT NULL,
  row INTEGER NOT NULL,
  before TEXT,
  after TEXT
) STRICT;
CREATE INDEX journal_batch ON journal (batch);
